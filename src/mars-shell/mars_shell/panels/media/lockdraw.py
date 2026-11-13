"""Cairo drawing for the lock screen's Now Bar: covers, text, controls, the wave, and the
spring it opens on. No GTK: it runs in the bar feed. cairo, Pango and PIL are loaded
only once the screen locks. The cover functions run on a worker thread: each makes its
own surfaces and contexts, and the main loop only paints what they return.
"""

import math
from pathlib import Path

import gi

from .wave import ALPHA, hills


def cover_surface(src: Path, px: int):
    """src's centre square (a 16:9 video thumbnail too), px×px, as a cairo surface.
    PIL decodes and scales (as the panel's art.py), and its pixels go straight into
    the surface."""
    import cairo
    from PIL import Image, ImageOps
    with Image.open(src) as img:
        img = ImageOps.exif_transpose(img) or img
        if img.mode.startswith("I"):  # 16-bit grey: convert() would clip it to white
            img = img.convert("I").point(lambda v: v / 256)
        img = img.convert("RGB")
    side = min(img.size)
    left, top = (img.width - side) // 2, (img.height - side) // 2
    img = img.crop((left, top, left + side, top + side)).resize((px, px), Image.LANCZOS)
    data = bytearray(img.tobytes("raw", "BGRX"))  # cairo's RGB24, little-endian
    return cairo.ImageSurface.create_for_data(data, cairo.FORMAT_RGB24, px, px, px * 4)


def scaled(surface, px: int):
    """surface shrunk to px×px, filtered properly: for a size painted every frame."""
    import cairo
    small = cairo.ImageSurface(cairo.FORMAT_RGB24, px, px)
    cr = cairo.Context(small)
    cr.scale(px / surface.get_width(), px / surface.get_height())
    cr.set_source_surface(surface)
    cr.get_source().set_filter(cairo.FILTER_GOOD)
    cr.paint()
    return small


def mean_colour(surface) -> tuple[float, float, float]:
    import cairo
    one = cairo.ImageSurface(cairo.FORMAT_RGB24, 1, 1)
    cr = cairo.Context(one)
    cr.scale(1 / surface.get_width(), 1 / surface.get_height())
    cr.set_source_surface(surface)
    cr.get_source().set_filter(cairo.FILTER_GOOD)  # averages when shrinking
    cr.paint()
    b, g, r = bytes(one.get_data())[:3]
    return r / 255, g / 255, b / 255


def blurred(cover):
    """cover, softly blurred: down to a few pixels, then back up in doublings, so
    little is left of it but its colours."""
    import cairo
    last, small = cover, cover.get_width()
    for step in (8, 16, 32, 64, 128, 256, small):
        tmp = cairo.ImageSurface(cairo.FORMAT_RGB24, step, step)
        tc = cairo.Context(tmp)
        tc.scale(step / small, step / small)
        tc.set_source_surface(last)
        tc.get_source().set_filter(cairo.FILTER_GOOD)
        tc.get_source().set_extend(cairo.EXTEND_PAD)
        tc.paint()
        last, small = tmp, step
    return last


def text_surface(markup: str, font: str, width: float, align: str = "left", wrap: bool = False):
    """markup drawn once, white, ellipsized (or wrapped) to width px: a surface to paint."""
    import cairo
    gi.require_version("Pango", "1.0")
    gi.require_version("PangoCairo", "1.0")
    from gi.repository import Pango, PangoCairo
    probe = cairo.Context(cairo.ImageSurface(cairo.FORMAT_ARGB32, 1, 1))
    layout = PangoCairo.create_layout(probe)
    layout.set_font_description(Pango.FontDescription.from_string(font))
    layout.set_width(int(width * Pango.SCALE))
    if wrap:
        layout.set_wrap(Pango.WrapMode.WORD_CHAR)
    else:
        layout.set_ellipsize(Pango.EllipsizeMode.END)
    layout.set_alignment(Pango.Alignment.CENTER if align == "center" else
                         Pango.Alignment.RIGHT if align == "right" else Pango.Alignment.LEFT)
    layout.set_markup(markup, -1)
    w, h = layout.get_pixel_size()
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, max(1, int(width)), max(1, h))
    cr = cairo.Context(surface)
    cr.set_source_rgb(1, 1, 1)
    PangoCairo.show_layout(cr, layout)
    return surface


def rounded(cr, x, y, w, h, r):
    r = max(0.0, min(r, w / 2, h / 2))
    cr.new_sub_path()
    cr.arc(x + w - r, y + r, r, -math.pi / 2, 0)
    cr.arc(x + w - r, y + h - r, r, 0, math.pi / 2)
    cr.arc(x + r, y + h - r, r, math.pi / 2, math.pi)
    cr.arc(x + r, y + r, r, math.pi, 1.5 * math.pi)
    cr.close_path()


def draw_control(cr, kind: str, cx: float, cy: float, scale: float, alpha: float = 1.0):
    """One of the Now Bar's controls, white, its corners rounded like One UI's:
    "previous" / "next" (a triangle against a bar), "play", "pause"."""
    import cairo
    cr.save()
    cr.translate(cx, cy)
    cr.scale(scale, scale)
    cr.set_source_rgba(1, 1, 1, alpha)
    cr.set_line_join(cairo.LINE_JOIN_ROUND)
    cr.set_line_cap(cairo.LINE_CAP_ROUND)

    def triangle(tip_x, back_x, half):  # rounded by stroking its outline as wide as the rounding
        cr.move_to(tip_x, 0)
        cr.line_to(back_x, -half)
        cr.line_to(back_x, half)
        cr.close_path()
        cr.set_line_width(5)
        cr.stroke_preserve()
        cr.fill()

    def bar(x, w, h):
        cr.set_line_width(w)
        cr.move_to(x, -h / 2 + w / 2)
        cr.line_to(x, h / 2 - w / 2)
        cr.stroke()

    cr.rectangle(-24, -24, 48, 48)  # all a control covers: the group is just this big
    cr.clip()
    cr.push_group()  # one shape: where outline and fill overlap, alpha doesn't add up
    cr.set_source_rgb(1, 1, 1)
    if kind == "pause":
        bar(-10, 10, 36)
        bar(10, 10, 36)
    elif kind == "play":
        triangle(15, -12, 17)
    else:
        d = -1 if kind == "previous" else 1
        triangle(d * 11, -d * 10, 13)
        bar(d * 15, 6, 28)
    cr.pop_group_to_source()
    cr.paint_with_alpha(alpha)
    cr.restore()


def draw_hills(cr, x0: float, x1: float, base: float, height: float, levels, colours, alpha: float):
    """The wave: a soft hill per band rising from the line x0..x1 at base, fading out
    toward both ends (wave.hills)."""
    if alpha <= 0:
        return
    for i, points in hills(x0, x1 - x0, base, height, levels):
        cr.move_to(*points[0])
        for x, y in points[1:]:
            cr.line_to(x, y)
        cr.close_path()
        r, g, b = colours[i % len(colours)]
        cr.set_source_rgba(r, g, b, alpha * ALPHA)
        cr.fill()


def lerp(a, b, t):
    return a + (b - a) * t


def ease(lo: float, hi: float, t: float) -> float:
    """0 before lo, 1 after hi, smoothly between."""
    u = min(1.0, max(0.0, (t - lo) / (hi - lo)))
    return u * u * (3 - 2 * u)
