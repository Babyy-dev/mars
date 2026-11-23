"""What you can do with a selection: copy, translate, search, image search, save, read QR codes."""

import base64
from concurrent.futures import ThreadPoolExecutor
import re
from dataclasses import dataclass
import io
import xml.etree.ElementTree as ET
import shutil
import tempfile
from datetime import datetime
from pathlib import Path
from urllib.parse import quote_plus

from PIL import Image

from . import jobs
from .config import CACHE_DIR, LENS_UPLOAD_URL, SAVE_DIR, SEARCH_URL


def png_bytes(image: Image.Image) -> bytes:
    buf = io.BytesIO()
    image.save(buf, "PNG")
    return buf.getvalue()


def copy_text(text: str) -> None:
    jobs.spawn(["wl-copy", "--type", "text/plain;charset=utf-8"], text.encode())


def copy_image(image: Image.Image) -> None:
    jobs.spawn(["wl-copy", "--type", "image/png"], png_bytes(image))


def open_url(url: str) -> None:
    jobs.spawn(["mars-app", "--", "xdg-open", url])


def web_search(text: str) -> None:
    open_url(SEARCH_URL.format(quote_plus(" ".join(text.split())[:500])))


def notify(title: str, body: str = "") -> None:
    jobs.spawn(["notify-send", "-a", "mars-lens", title, body])


@dataclass
class Translation:
    text: str
    source: str  # language names as Google reports them, e.g. "Français", "English"
    target: str
    same_language: bool  # the text was already in the target language


TRANS_FLAGS = ["-no-ansi", "-no-autocorrect", "-show-original", "n", "-show-original-phonetics", "n",
               "-show-translation", "y", "-show-translation-phonetics", "n", "-show-prompt-message", "n",
               "-show-languages", "y", "-show-original-dictionary", "n", "-show-dictionary", "n",
               "-show-alternatives", "n"]
LANG_LINE = re.compile(r"^\[ (.+) -> (.+) \]$")


def translate(text: str, target: str) -> Translation:
    """Blocking. Source language is auto-detected. Line breaks are kept."""
    if not shutil.which("trans"):
        raise RuntimeError("needs translate-shell:  sudo pacman -S translate-shell")
    res = jobs.run(["trans", *TRANS_FLAGS, f":{target}", text], timeout=25)
    out = res.stdout.decode(errors="replace").rstrip("\n")
    if res.returncode != 0 or not out:
        raise RuntimeError(res.stderr.decode(errors="replace").strip() or "translation failed (offline?)")
    lines = out.split("\n")
    match = LANG_LINE.match(lines[-1])
    if not match:  # translate-shell leaves the language line out when nothing was translated
        return Translation(out, "", "", same_language=True)
    source, target = decode_escapes(match[1]), decode_escapes(match[2])
    return Translation("\n".join(lines[:-1]).rstrip("\n"), source, target, source == target)


MARKER = re.compile(r"[\[【［]\s*(\d+)\s*[\]】］]")
CHUNK_CHARS = 1800


def translate_many(texts: list[str], target: str) -> list[str | None]:
    """Translate many short texts in a few requests: they're packed into chunks of
    "[1] text [2] text …" (the markers survive translation), up to 3 chunks in parallel.
    translate-shell sends one request per input line, so a screen of ~100 paragraphs as
    lines would be ~100 requests in a row (16s, and Google starts refusing)."""
    chunks, cur, size = [], [], 0
    for i, text in enumerate(texts):
        piece = f"[{i + 1}] {' '.join(text.split())}"
        if cur and size + len(piece) > CHUNK_CHARS:
            chunks.append(cur)
            cur, size = [], 0
        cur.append(piece)
        size += len(piece) + 1
    if cur:
        chunks.append(cur)
    out: list[str | None] = [None] * len(texts)
    with ThreadPoolExecutor(3) as pool:
        results = list(pool.map(lambda ch: translate(" ".join(ch), target).text, chunks))
    for result in results:
        parts = MARKER.split(result)  # ["", "1", "text", "2", "text", ...]
        for num, body in zip(parts[1::2], parts[2::2]):
            i = int(num) - 1
            if 0 <= i < len(out) and body.strip():
                out[i] = body.strip()
    return out


def decode_escapes(name: str) -> str:
    """translate-shell prints some names as Fran\\u{e7}ais."""
    return re.sub(r"\\u\{([0-9a-fA-F]+)\}", lambda m: chr(int(m[1], 16)), name)


def same_text(a: str, b: str) -> bool:
    norm = lambda t: re.sub(r"[\W_]+", "", t.casefold())  # noqa: E731
    return norm(a) == norm(b)


LENS_PAGE = """<!doctype html><meta charset="utf-8"><title>Google Lens</title>
<body style="background:#111;color:#aaa;font:14px sans-serif">uploading to Google Lens…
<form id="f" method="POST" enctype="multipart/form-data" action="{action}">
<input type="file" name="encoded_image" id="i" hidden></form>
<script>
const bin = atob("{data}");
const bytes = new Uint8Array(bin.length);
for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
const dt = new DataTransfer();
dt.items.add(new File([bytes], "image.png", {{type: "image/png"}}));
document.getElementById("i").files = dt.files;
document.getElementById("f").submit();
</script>
"""
LENS_MAX_SIDE = 2000  # Lens downsizes anyway; keeps the page small for full-screen 4K grabs


def open_lens(image: Image.Image) -> None:
    """Google Lens on the image, in the browser. The browser has to do the upload itself:
    the results URL is bound to the session cookie Google sets on the upload response, so a
    URL fetched by curl opens as "expired visual" in a browser that never saw that cookie.
    So: a local page that builds the file in JS and auto-submits the upload form."""
    if max(image.size) > LENS_MAX_SIDE:
        image = image.copy()
        image.thumbnail((LENS_MAX_SIDE, LENS_MAX_SIDE))
    action = f"{LENS_UPLOAD_URL}?hl=en&st={int(datetime.now().timestamp() * 1000)}"
    page = LENS_PAGE.format(action=action, data=base64.b64encode(png_bytes(image)).decode())
    CACHE_DIR.mkdir(parents=True, exist_ok=True)
    path = CACHE_DIR / "lens-upload.html"  # overwritten each time; the browser reads it once
    path.write_text(page)
    open_url(path.as_uri())


def find_codes(image: Image.Image) -> list[tuple[str, tuple[int, int, int, int]]]:
    """QR codes and barcodes (zbar): [(content, (x0, y0, x1, y1) in image pixels)]."""
    if not shutil.which("zbarimg"):
        return []
    with tempfile.NamedTemporaryFile(suffix=".png") as tmp:
        tmp.write(png_bytes(image))
        tmp.flush()
        res = jobs.run(["zbarimg", "-q", "--xml", tmp.name], timeout=10)
    if not res.stdout.strip():
        return []
    ns = {"z": "http://zbar.sourceforge.net/2008/barcode"}
    codes = []
    for sym in ET.fromstring(res.stdout).iterfind(".//z:symbol", ns):
        data = sym.find("z:data", ns)
        if data is None or not data.text:
            continue
        text = data.text
        if data.get("format") == "base64":
            text = base64.b64decode(text).decode(errors="replace")
        pts = [tuple(int(v) for v in pt.split(",")) for pt in sym.find("z:polygon", ns).get("points").split()]
        xs, ys = [x for x, _ in pts], [y for _, y in pts]
        codes.append((text.strip(), (min(xs), min(ys), max(xs), max(ys))))
    return codes


def read_codes(image: Image.Image) -> list[str]:
    return list(dict.fromkeys(text for text, _ in find_codes(image)))


def save(image: Image.Image) -> Path:
    SAVE_DIR.mkdir(parents=True, exist_ok=True)
    path = SAVE_DIR / f"lens-{datetime.now():%Y-%m-%d-%H%M%S}.png"
    image.save(path)
    return path
