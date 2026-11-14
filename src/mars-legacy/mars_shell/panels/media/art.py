"""The panel's cover images (worker threads): the art itself, the backdrop's blurred
copies, and the colour the card's accents take from it. PIL does the work; GDK only
wraps the result as textures.
"""

import colorsys
import threading
from collections import OrderedDict

from gi.repository import Gdk, GLib
from PIL import Image, ImageEnhance, ImageFilter, ImageStat

from .common import art_file, log

ART_PX = 72
ART_KEEP = 3           # covers kept decoded (~250 KB each), so reopening on a track shows it at once
BACKDROP_MAX = 0.35    # mean luminance the backdrop may reach (dark theme)
BACKDROP_SOURCE = 160  # px: the cover is shrunk to this, then...
BACKDROP_BLUR = 22     # px: ...blurred this much, once, when it loads, so only colour
                       # fields are left to scale up (widgets.Backdrop blurs them again,
                       # together, on the GPU)


def luminance(hex_color: str) -> float:
    r, g, b = (int(hex_color[i:i + 2], 16) / 255 for i in (1, 3, 5))
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def accent_of(img: Image.Image, dark: bool) -> str | None:
    """The cover's most characteristic colour, nudged so it reads on the panel.
    None for grey covers: the theme's foreground does better than a muddy grey."""
    small = img.convert("RGB").resize((48, 48))
    quant = small.quantize(colors=8, method=Image.Quantize.MEDIANCUT)
    palette = quant.getpalette()
    best, best_score = None, 0.0
    for count, idx in quant.getcolors():
        r, g, b = (c / 255 for c in palette[idx * 3: idx * 3 + 3])
        h, l, s = colorsys.rgb_to_hls(r, g, b)
        score = count * (0.1 + s) * (0.25 if l < 0.12 or l > 0.92 else 1)
        if s >= 0.18 and score > best_score:
            best, best_score = (h, l, s), score
    if not best:
        return None
    h, l, s = best
    l = max(l, 0.68) if dark else min(l, 0.40)
    s = min(max(s, 0.35), 0.75)
    r, g, b = colorsys.hls_to_rgb(h, l, s)
    return f"#{round(r * 255):02x}{round(g * 255):02x}{round(b * 255):02x}"


def texture(img: Image.Image) -> Gdk.Texture:
    img = img.convert("RGBA")
    return Gdk.MemoryTexture.new(img.width, img.height, Gdk.MemoryFormat.R8G8B8A8,
                                 GLib.Bytes.new(img.tobytes()), img.width * 4)


_made = OrderedDict()  # art_key -> what load_art made of it, newest last
_made_lock = threading.Lock()


def art_key(url: str, path, dark: bool, scale: int) -> tuple:
    """A cover as made: browsers reuse a file name for the next track's art, so the
    file's time is part of it."""
    try:
        stamp = path.stat().st_mtime_ns if path else 0
    except OSError:
        stamp = 0
    return url, stamp, dark, scale


def cached_art(url: str, dark: bool, scale: int):
    """What load_art made of this cover lately, or None (any thread)."""
    key = art_key(url, art_file(url, fetch=False), dark, scale)
    with _made_lock:
        made = _made.get(key)
        if made:
            _made.move_to_end(key)
        return made


def load_art(url: str, dark: bool, scale: int):
    """Blocking (worker thread): (art texture, backdrop texture, accent) or None."""
    path = art_file(url)
    if not path:
        return None
    key = art_key(url, path, dark, scale)
    with _made_lock:
        made = _made.get(key)
    if made:
        return made
    made = make_art(path, dark, scale)
    if made:
        with _made_lock:
            _made[key] = made
            while len(_made) > ART_KEEP:
                _made.popitem(last=False)
    return made


def make_art(path, dark: bool, scale: int):
    """The cover file decoded, squared and sized for the card, with its backdrop and accent."""
    try:
        with Image.open(path) as src:
            if src.mode.startswith("I"):  # 16-bit grey: convert() would clip it to white
                src = src.convert("I").point(lambda v: v / 256)
            img = src.convert("RGB")
    except (OSError, ValueError) as e:
        log(f"can't read cover {path}: {e}")
        return None
    side = min(img.size)  # centre square: YouTube thumbnails are 16:9
    left, top = (img.width - side) // 2, (img.height - side) // 2
    square = img.crop((left, top, left + side, top + side)).resize((ART_PX * scale,) * 2, Image.LANCZOS)
    return texture(square), tuple(map(texture, backdrop_images(img, dark))), accent_of(img, dark)


def backdrop_images(img: Image.Image, dark: bool) -> tuple[Image.Image, Image.Image]:
    """The cover as the backdrop's source: small, richer than it is, blurred,
    and capped in brightness (darkness, on a light theme) so a pale cover can't
    drown the text. Two of it: whole, for the layer that fills the card, and a
    round soft-edged one for the layers swirling over it, so no edge ever shows."""
    side = min(img.size)
    left, top = (img.width - side) // 2, (img.height - side) // 2
    small = img.crop((left, top, left + side, top + side)).resize((BACKDROP_SOURCE,) * 2, Image.LANCZOS)
    small = ImageEnhance.Color(small).enhance(1.6).filter(ImageFilter.GaussianBlur(BACKDROP_BLUR))
    mean = luminance("#%02x%02x%02x" % tuple(round(c) for c in ImageStat.Stat(small).mean[:3]))
    if dark and mean > BACKDROP_MAX:
        small = Image.eval(small, lambda v: round(v * BACKDROP_MAX / mean))
    elif not dark and mean < 1 - BACKDROP_MAX:
        small = Image.eval(small, lambda v: round(255 - (255 - v) * BACKDROP_MAX / (1 - mean)))
    # radial_gradient: 0 at the centre, 181 at the middle of an edge, 255 in a
    # corner. Solid a third of the way out, fading to nothing by the edge.
    mask = Image.radial_gradient("L").resize(small.size).point(
        lambda v: round(255 * min(1.0, max(0.0, (181 - v) / 121)) ** 1.5))
    soft = small.convert("RGBA")
    soft.putalpha(mask)
    return small, soft
