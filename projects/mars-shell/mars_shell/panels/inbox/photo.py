"""Pictures in a conversation: a photo's, a video's, a sticker's place, and what fills it.

The place is fixed before anything is drawn, from the size the picture was sent at: as
wide as the bubble allows, as tall as its own shape asks, within limits (a phone's
screenshot is cropped, not shrunk to a sliver). Until the picture is here, the small
blurry preview that came with the message fills it.

A picture is decoded once, off the main loop, at the size it is shown at on this screen
(its scale counted), never whole: a phone's photo whole is tens of MB as a texture, and
a long chat has many."""

from concurrent.futures import ThreadPoolExecutor

from gi.repository import Gdk, GdkPixbuf, GLib, Graphene, Gsk, Gtk

TALL = 1.3           # a photo's place is at most this many times its width tall...
WIDE = 0.45          # ...and at least this
VERY_TALL = 2.0      # taller than this many times its width (a screenshot): shown from its top
STICKER = 150        # px, a sticker's place (it keeps its own shape inside it)

_decoder = ThreadPoolExecutor(max_workers=2, thread_name_prefix="inbox-photo")


def place(width: int, height: int, across: int) -> tuple[int, int]:
    """The place for a picture sent at width x height, in a bubble `across` px wide."""
    if width <= 0 or height <= 0:
        return across, round(across * 0.75)
    return across, round(across * min(TALL, max(WIDE, height / width)))


def scale_of(widget: Gtk.Widget) -> float:
    """How many pixels a px is where the widget is (2 before it is anywhere: sharp either way)."""
    native = widget.get_native()
    surface = native.get_surface() if native else None
    if surface is None:
        return 2.0
    try:
        return max(1.0, surface.get_scale())  # (fractional: GTK 4.12)
    except AttributeError:
        return float(max(1, widget.get_scale_factor()))


def decode(path: str, width: int, height: int, cover: bool) -> GdkPixbuf.Pixbuf | None:
    """The picture at `path`, decoded to cover (or fit in) width x height pixels, never
    bigger than it is. Runs on a worker thread."""
    try:
        _format, w, h = GdkPixbuf.Pixbuf.get_file_info(path)
        if not w or not h:
            return GdkPixbuf.Pixbuf.new_from_file(path)
        s = (max if cover else min)(width / w, height / h)
        if s >= 1:
            pixbuf = GdkPixbuf.Pixbuf.new_from_file(path)
        else:
            pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_scale(path, max(1, round(w * s)), max(1, round(h * s)), False)
        return pixbuf.apply_embedded_orientation() or pixbuf
    except (GLib.Error, TypeError):
        return None


class Photo(Gtk.Widget):
    """A picture in a place of exactly the size given, whatever its pixels: covering it
    (cropped to it) or, `fit`, inside it whole. load(path) fills it from a file, off the
    main loop; set_texture() with what is already decoded."""

    __gtype_name__ = "MarsInboxPhoto"

    def __init__(self, texture: Gdk.Texture | None, width: int, height: int, fit: bool = False, **kw):
        super().__init__(overflow=Gtk.Overflow.HIDDEN, **kw)
        self.texture, self.size, self.fit = texture, (max(1, width), max(1, height)), fit
        self.loading = 0  # (a later load wins over an earlier one still running)

    def set_texture(self, texture: Gdk.Texture | None) -> None:
        self.texture = texture
        self.queue_draw()

    def load(self, path: str, then=None) -> None:
        """Fill it from `path`; then(ok) once done."""
        self.loading += 1
        loading, scale = self.loading, scale_of(self)
        w, h = round(self.size[0] * scale), round(self.size[1] * scale)

        def done(future) -> None:
            pixbuf = future.result()

            def show() -> bool:
                if loading == self.loading:
                    if pixbuf is not None:
                        self.set_texture(Gdk.Texture.new_for_pixbuf(pixbuf))
                    if then:
                        then(pixbuf is not None)
                return GLib.SOURCE_REMOVE
            GLib.idle_add(show)
        _decoder.submit(decode, path, w, h, not self.fit).add_done_callback(done)

    def do_measure(self, orientation, _for_size):
        side = self.size[0 if orientation == Gtk.Orientation.HORIZONTAL else 1]
        return side, side, -1, -1

    def do_snapshot(self, snap) -> None:
        if self.texture is None:
            return
        w, h = self.get_width(), self.get_height()
        tw, th = self.texture.get_width(), self.texture.get_height()
        s = (min if self.fit else max)(w / tw, h / th)
        dw, dh = tw * s, th * s
        x = (w - dw) / 2
        # a very tall picture (a screenshot) shows its top, where what it is about starts
        y = 0 if not self.fit and th / tw > VERY_TALL else (h - dh) / 2
        clip, at = Graphene.Rect(), Graphene.Rect()
        clip.init(0, 0, w, h)
        at.init(x, y, dw, dh)
        snap.push_clip(clip)
        snap.append_scaled_texture(self.texture, Gsk.ScalingFilter.TRILINEAR, at)
        snap.pop()


Photo.set_css_name("picture")


def preview(path: str) -> Gdk.Texture | None:
    """The small preview that came with a message (a few kB: decoded right here), made
    smaller still: stretched over the place, it is then soft instead of blocky (a blur
    for nothing)."""
    try:
        pixbuf = GdkPixbuf.Pixbuf.new_from_file(path)
        w, h = pixbuf.get_width(), pixbuf.get_height()
        pixbuf = pixbuf.scale_simple(max(1, w // 4), max(1, h // 4), GdkPixbuf.InterpType.BILINEAR)
        return Gdk.Texture.new_for_pixbuf(pixbuf)
    except (GLib.Error, TypeError, AttributeError):
        return None
