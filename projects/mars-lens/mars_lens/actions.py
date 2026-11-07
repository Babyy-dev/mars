"""What you can do with a selection: copy, translate, search, image search, save, read QR codes."""

import base64
import io
import xml.etree.ElementTree as ET
import shutil
import tempfile
from datetime import datetime
from pathlib import Path
from urllib.parse import quote_plus

from PIL import Image

from . import jobs
from .config import LENS_UPLOAD_URL, SAVE_DIR, SEARCH_URL, TRANSLATE_TO, USER_AGENT


def png_bytes(image: Image.Image) -> bytes:
    buf = io.BytesIO()
    image.save(buf, "PNG")
    return buf.getvalue()


def copy_text(text: str) -> None:
    jobs.spawn(["wl-copy", "--type", "text/plain;charset=utf-8"], text.encode())


def copy_image(image: Image.Image) -> None:
    jobs.spawn(["wl-copy", "--type", "image/png"], png_bytes(image))


def open_url(url: str) -> None:
    jobs.spawn(["uwsm-app", "--", "xdg-open", url])


def web_search(text: str) -> None:
    open_url(SEARCH_URL.format(quote_plus(" ".join(text.split())[:500])))


def notify(title: str, body: str = "") -> None:
    jobs.spawn(["notify-send", "-a", "mars-lens", title, body])


def translate(text: str) -> str:
    """Blocking. Source language is auto-detected."""
    if not shutil.which("trans"):
        raise RuntimeError("needs translate-shell:  sudo pacman -S translate-shell")
    res = jobs.run(["trans", "-brief", "-no-ansi", "-no-autocorrect", f":{TRANSLATE_TO}", text], timeout=20)
    out = res.stdout.decode(errors="replace").strip()
    if res.returncode != 0 or not out:
        raise RuntimeError(res.stderr.decode(errors="replace").strip() or "translation failed (offline?)")
    return out


def lens_url(image: Image.Image) -> str:
    """Blocking. Uploads the image to Google Lens and returns the results URL."""
    with tempfile.NamedTemporaryFile(suffix=".png") as tmp:
        tmp.write(png_bytes(image))
        tmp.flush()
        res = jobs.run([
            "curl", "-sS", "--max-time", "20", "-o", "/dev/null", "-w", "%{http_code} %{redirect_url}",
            "-A", USER_AGENT, "-F", f"encoded_image=@{tmp.name};type=image/png",
            f"{LENS_UPLOAD_URL}?hl=en&st={int(datetime.now().timestamp() * 1000)}",
        ], timeout=25)
    status, _, url = res.stdout.decode().strip().partition(" ")
    if res.returncode != 0 or not url.startswith("https://"):
        detail = res.stderr.decode(errors="replace").strip() or f"HTTP {status}"
        raise RuntimeError(f"Google Lens upload failed ({detail})")
    return url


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
