"""Pictures in a conversation: a photo's, a video's, a sticker's place, and what fills it.

The place is fixed before anything is drawn, from the size the picture was sent at: as
wide as the bubble allows, as tall as its own shape asks, within limits (a phone's
screenshot is cropped, not shrunk to a sliver). Until the picture is here, the small
blurry preview that came with the message fills it.

A picture is decoded once, off the main loop, at the size it is shown at on this screen
(its scale counted), never whole: a phone's photo whole is tens of MB as a texture, and
a long chat has many. Pillow decodes (a JPEG at a fraction of its size where that is
enough: its own shortcut); GdkPixbuf only takes what Pillow can't read (HEIC and such),
as it goes through glycin's sandboxed loaders, ~3x the processor time a photo (measured
2026-11-13: 27 ms against 8 for a 1600 px photo).

A sticker that moves (an animated WebP) is decoded once into its frames at its shown
size, and stepped through on a timer only while it is to move (Frames, AnimatedPhoto)."""

from concurrent.futures import ThreadPoolExecutor

from gi.repository import Gdk, GdkPixbuf, GLib, Graphene, Gsk, Gtk
from PIL import Image, ImageOps

TALL = 1.3           # a photo's place is at most this many times its width tall...
WIDE = 0.45          # ...and at least this
VERY_TALL = 2.0      # taller than this many times its width (a screenshot): shown from its top
STICKER = 150        # px, a sticker's place (it keeps its own shape inside it)
FULL_SIDE = 8192     # px: the most of a photo ever decoded (zoomed in, in the viewer)
FRAMES_BYTES = 24 << 20  # a moving sticker's frames, at most (more: it stays still)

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


def texture_of(image: Image.Image) -> Gdk.Texture:
    """A Pillow image as a texture (made on any thread: a texture never changes)."""
    if image.mode not in ("RGB", "RGBA"):
        image = image.convert("RGBA" if "A" in image.getbands() or "transparency" in image.info else "RGB")
    alpha = image.mode == "RGBA"
    fmt = Gdk.MemoryFormat.R8G8B8A8 if alpha else Gdk.MemoryFormat.R8G8B8
    return Gdk.MemoryTexture.new(image.width, image.height, fmt, GLib.Bytes.new(image.tobytes()),
                                 image.width * (4 if alpha else 3))


def _pixbuf(path: str, width: int, height: int, cover: bool) -> Gdk.Texture | None:
    """What Pillow can't read, through GdkPixbuf (glycin)."""
    try:
        _format, w, h = GdkPixbuf.Pixbuf.get_file_info(path)
        if not w or not h:
            pixbuf = GdkPixbuf.Pixbuf.new_from_file(path)
        else:
            s = (max if cover else min)(width / w, height / h)
            if s >= 1:
                pixbuf = GdkPixbuf.Pixbuf.new_from_file(path)
            else:
                pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_scale(path, max(1, round(w * s)), max(1, round(h * s)),
                                                                  False)
        pixbuf = pixbuf.apply_embedded_orientation() or pixbuf
        return Gdk.Texture.new_for_pixbuf(pixbuf)
    except (GLib.Error, TypeError):
        return None


def decode(path: str, width: int, height: int, cover: bool) -> Gdk.Texture | None:
    """The picture at `path`, decoded to cover (or fit in) width x height pixels, never
    bigger than it is. Runs on a worker thread."""
    try:
        with Image.open(path) as image:
            # a JPEG decodes at 1/2, 1/4, 1/8 when that still covers the place (either way
            # up: its turn comes after)
            image.draft("RGB", (max(width, height), max(width, height)))
            image = ImageOps.exif_transpose(image)
            w, h = image.size
            s = (max if cover else min)(width / w, height / h)
            if s < 1:
                image = image.resize((max(1, round(w * s)), max(1, round(h * s))), Image.Resampling.BICUBIC,
                                     reducing_gap=2.0)
            return texture_of(image)
    except (OSError, ValueError, Image.DecompressionBombError):
        return _pixbuf(path, width, height, cover)


def decode_full(path: str) -> Gdk.Texture | None:
    """The picture whole (to look closely: zoomed in), within FULL_SIDE."""
    return decode(path, FULL_SIDE, FULL_SIDE, cover=False)


class Frames:
    """A moving sticker's frames at its shown size, and how long each shows (ms); one
    frame for one that can't move (or would take too much memory to)."""

    def __init__(self, textures: list, durations: list[int]):
        self.textures, self.durations = textures, durations

    @staticmethod
    def decode(path: str, width: int, height: int) -> "Frames | None":
        try:
            with Image.open(path) as image:
                count = getattr(image, "n_frames", 1)
                w, h = image.size
                s = min(1.0, min(width / w, height / h))
                size = (max(1, round(w * s)), max(1, round(h * s)))
                if count * size[0] * size[1] * 4 > FRAMES_BYTES:
                    count = 1
                textures, durations = [], []
                for i in range(count):
                    image.seek(i)
                    frame = image.convert("RGBA")
                    if frame.size != size:
                        frame = frame.resize(size, Image.Resampling.BICUBIC)
                    textures.append(texture_of(frame))
                    durations.append(max(20, int(image.info.get("duration", 80) or 80)))
                return Frames(textures, durations)
        except (OSError, ValueError, EOFError):
            texture = _pixbuf(path, width, height, cover=False)
            return Frames([texture], [0]) if texture is not None else None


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
            texture = future.result()

            def show() -> bool:
                if loading == self.loading:
                    if texture is not None:
                        self.set_texture(texture)
                    if then:
                        then(texture is not None)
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


class Moving:
    """A moving sticker in a Photo: its frames decoded (load(path)), stepped through on a
    timer, which wakes only at the sticker's own pace, and only between move(True) and
    move(False)."""

    def __init__(self, photo: Photo):
        self.photo, self.frames, self.at, self.timer, self.wanted = photo, None, 0, 0, False

    def load(self, path: str) -> None:
        scale = scale_of(self.photo)
        w, h = round(self.photo.size[0] * scale), round(self.photo.size[1] * scale)

        def done(future) -> None:
            frames = future.result()

            def show() -> bool:
                if frames is not None and frames.textures:
                    self.frames = frames
                    self.photo.set_texture(frames.textures[0])
                    self.move(self.wanted)
                return GLib.SOURCE_REMOVE
            GLib.idle_add(show)
        _decoder.submit(Frames.decode, path, w, h).add_done_callback(done)

    def moves(self) -> bool:
        return self.frames is not None and len(self.frames.textures) > 1

    def move(self, moving: bool) -> None:
        self.wanted = moving
        if not moving or not self.moves():
            if self.timer:
                GLib.source_remove(self.timer)
                self.timer = 0
            return
        if not self.timer:
            self.timer = GLib.timeout_add(self.frames.durations[self.at], self.step)

    def step(self) -> bool:
        self.at = (self.at + 1) % len(self.frames.textures)
        self.photo.set_texture(self.frames.textures[self.at])
        self.timer = GLib.timeout_add(self.frames.durations[self.at], self.step)
        return GLib.SOURCE_REMOVE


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
