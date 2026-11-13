"""Tesseract OCR with word boxes (TSV output)."""

import io
import shutil
from dataclasses import dataclass

from PIL import Image, ImageOps, ImageStat

from . import jobs
from .config import OCR_LANGS


@dataclass
class Word:
    text: str
    x: float  # box in the coordinates of the image passed to read()
    y: float
    w: float
    h: float
    line: tuple[int, int, int]  # (block, paragraph, line), for reading order and joining

    def moved(self, dx: float, dy: float, scale: float) -> "Word":
        """Same word, box mapped into another space: (p + d) / scale."""
        return Word(self.text, (self.x + dx) / scale, (self.y + dy) / scale, self.w / scale, self.h / scale, self.line)


def available() -> bool:
    return shutil.which("tesseract") is not None


def prepare(image: Image.Image) -> tuple[Image.Image, int]:
    """Grayscale, dark-on-light, small text upscaled: what tesseract reads best."""
    gray = ImageOps.grayscale(image)
    if ImageStat.Stat(gray).median[0] < 128:  # light text on a dark theme
        gray = ImageOps.invert(gray)
    factor = 2 if max(gray.size) < 1600 else 1
    if factor > 1:
        gray = gray.resize((gray.width * factor, gray.height * factor), Image.LANCZOS)
    return gray, factor


def read(image: Image.Image, psm: int = 3) -> list[Word]:
    gray, factor = prepare(image)
    buf = io.BytesIO()
    gray.save(buf, "PNG", compress_level=1)
    cmd = ["tesseract", "stdin", "stdout", "-l", OCR_LANGS, "--psm", str(psm), "tsv"]
    # tesseract's OpenMP threading makes it slower here (3.4s -> 2.0s for a full screen without it)
    res = jobs.run(cmd, buf.getvalue(), timeout=60, env={"OMP_THREAD_LIMIT": "1"})
    if res.returncode != 0:
        raise RuntimeError(res.stderr.decode(errors="replace").strip() or "tesseract failed")
    words = []
    for row in res.stdout.decode(errors="replace").splitlines()[1:]:
        cols = row.split("\t")
        if len(cols) < 12 or cols[0] != "5" or not cols[11].strip():
            continue
        if float(cols[10]) < 30:  # conf: drop noise read off icons and borders
            continue
        block, par, line = int(cols[2]), int(cols[3]), int(cols[4])
        left, top, w, h = (int(c) / factor for c in cols[6:10])
        words.append(Word(cols[11].strip(), left, top, w, h, (block, par, line)))
    return words  # tesseract already emits reading order


def text_of(words: list[Word]) -> str:
    """Words on a line joined by spaces, lines by newlines, paragraphs by a blank line."""
    out, prev = [], None
    for word in words:
        if prev is None:
            pass
        elif word.line == prev:
            out.append(" ")
        elif word.line[:2] == prev[:2]:
            out.append("\n")
        else:
            out.append("\n\n")
        out.append(word.text)
        prev = word.line
    return "".join(out)
