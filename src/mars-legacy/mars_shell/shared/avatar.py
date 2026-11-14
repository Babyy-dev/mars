"""Avatar: a person's (or a group's) round picture, or their initials on a quiet disc when
there is none. The inbox's chats and messages use it.

Pictures are small files a daemon keeps; each is decoded once at twice the size asked (for
a scaled output) and kept while anything shows it, a few more besides (KEPT)."""

import os

from gi.repository import GdkPixbuf, GLib, Gdk, Graphene, Gsk, Gtk, Pango

from .tokens import BADGE_ALPHA, FONT_TEXT_NAME

KEPT = 64
_textures: dict[tuple, Gdk.Texture | None] = {}  # (path, mtime, px) -> texture


def texture(path: str, px: int) -> Gdk.Texture | None:
    """The middle square of the picture at `path`, px wide; None if it can't be read."""
    try:
        key = (path, os.stat(path).st_mtime_ns, px)
    except OSError:
        return None
    if key in _textures:
        return _textures[key]
    try:
        pb = GdkPixbuf.Pixbuf.new_from_file(path)
        side = min(pb.get_width(), pb.get_height())
        pb = pb.new_subpixbuf((pb.get_width() - side) // 2, (pb.get_height() - side) // 2, side, side)
        if side > px:
            pb = pb.scale_simple(px, px, GdkPixbuf.InterpType.BILINEAR)
        tex = Gdk.Texture.new_for_pixbuf(pb)
    except GLib.Error:
        tex = None
    while len(_textures) >= KEPT:
        del _textures[next(iter(_textures))]
    _textures[key] = tex
    return tex


def initials(name: str) -> str:
    """"Judy Clark" -> "RB", "Charlie davis" -> "KM", "+91 98..." -> "#"."""
    words = [w for w in name.split() if w[:1].isalnum()]
    letters = [w[0] for w in words if w[0].isalpha()]
    if not letters:
        return "#"
    return (letters[0] + (letters[1] if len(letters) > 1 else "")).upper()


class Avatar(Gtk.Widget):
    __gtype_name__ = "MarsAvatar"

    def __init__(self, size: int = 36, **kw):
        kw.setdefault("valign", Gtk.Align.CENTER)
        super().__init__(**kw)
        self.size = size
        self.picture = None
        self.letters = ""
        self.layout = None

    def do_measure(self, _orientation, _for_size):
        # (its own size, its CSS margins outside it: a size request would take them out of it)
        return self.size, self.size, -1, -1

    def do_get_request_mode(self):
        return Gtk.SizeRequestMode.CONSTANT_SIZE

    def set(self, name: str, picture: str = "") -> None:
        """picture: a file, or "" for the initials of `name`."""
        self.picture = texture(picture, self.size * 2) if picture else None
        letters = initials(name)
        if letters != self.letters:
            self.letters, self.layout = letters, None
        self.queue_draw()

    def do_snapshot(self, snap) -> None:
        size = min(self.get_width(), self.get_height())
        if size <= 0:
            return
        rect = Graphene.Rect()
        rect.init((self.get_width() - size) / 2, (self.get_height() - size) / 2, size, size)
        disc = Gsk.RoundedRect()
        disc.init_from_rect(rect, size / 2)
        snap.push_rounded_clip(disc)
        if self.picture is not None:
            snap.append_scaled_texture(self.picture, Gsk.ScalingFilter.TRILINEAR, rect)
        else:
            color = self.get_color()
            fill = Gdk.RGBA()
            fill.red, fill.green, fill.blue, fill.alpha = color.red, color.green, color.blue, color.alpha * BADGE_ALPHA
            snap.append_color(fill, rect)
            if self.layout is None:
                self.layout = self.create_pango_layout(self.letters)
                font = Pango.FontDescription()
                font.set_family(FONT_TEXT_NAME)
                font.set_weight(Pango.Weight.SEMIBOLD)
                font.set_absolute_size(round(self.size * 0.38) * Pango.SCALE)
                self.layout.set_font_description(font)
            _ink, logical = self.layout.get_pixel_extents()
            point = Graphene.Point()
            point.init(rect.origin.x + (size - logical.width) / 2 - logical.x,
                       rect.origin.y + (size - logical.height) / 2 - logical.y)
            snap.save()
            snap.translate(point)
            ink = Gdk.RGBA()
            ink.red, ink.green, ink.blue, ink.alpha = color.red, color.green, color.blue, color.alpha * 0.8
            snap.append_layout(self.layout, ink)
            snap.restore()
        snap.pop()


Avatar.set_css_name("avatar")
