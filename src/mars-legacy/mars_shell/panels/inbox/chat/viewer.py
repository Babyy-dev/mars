"""Viewer: a conversation's photos and videos, one at a time over the whole Inbox window.

    Alice · 13 Nov, 14:02 · 3 of 14      [show in chat] [copy] [open in an app] [x]
    [<]                 the photo, or the video                    [>]
                          its caption
          [ ][ ][ ][#][ ][ ]   the conversation's, the one shown ringed

Behind it, the conversation itself, dimmed and blurred: drawn once as it opens (a small
picture of the window, blurred, then stretched: soft anyway), so a video's every frame
costs no more than over black. The photo grows out of its place in the conversation as
it opens and goes back into it as it closes (to where the one shown last is, if that is
in sight; else it fades). The strip under it is what Left and Right step to; a click on
one goes there, the wheel looks along it. The photos either side are decoded ahead, so
a step shows the next one whole at once.

A photo is decoded at the size of the room it has (and again if that grows); the first
time it is zoomed past that, it is decoded whole, once. Zooming and moving it about is the
graphics card's work from then on: the picture is drawn bigger, not decoded again. Until a
photo is here, the small one from the conversation (or the preview that came with it)
stands in, so stepping through is never a blank screen.

A video plays with GTK's own controls (GStreamer: decoded by the graphics card where it
can, which here it can, H.264 to AV1), once it has been stayed on a moment (stepping
through starts nothing). One not here yet plays as it comes where it can be checked as it
comes (stream(message, then): the daemon's Stream; players.Feed), and moves onto its file
once that is whole; else it plays once fetched. Leaving it, or the viewer, stops it.

Zoom: the mouse wheel, a pinch, + and -, or a double click (fit, or one to one and back);
0 fits it again. A drag moves a zoomed photo, as does scrolling on a touchpad. Left and
Right step through the conversation's pictures, sliding (as do two fingers sideways on a
touchpad, or a drag: the picture follows them, the next one beside it, and goes over when
let go past a quarter of the way or flicked; a click outside the picture closes it),
Home and End go to its first and last, Space plays or pauses a video, Ctrl+C copies the
photo (a video: its file), Escape closes. It holds no service: items() lists the messages, fetch(message, then) brings one's
file (then(path or None)), small(id) the conversation's own small picture of it."""

import math
import time

from gi.repository import Gdk, Gio, GLib, GObject, Graphene, Gsk, Gtk, Pango
from PIL import Image

from mars_shell.shared.motion import ENTER, GLIDE, LEAVE, LEAVE_LIMIT_MS, PAGE, Spring, Ticker
from mars_shell.shared.rows import GLYPH_BACK, GLYPH_NEXT, box, label
from mars_shell.shared.tokens import CONTROL

from ..look import GLYPH_CLOSE, GLYPH_INBOX, GLYPH_OPEN, GLYPH_PLAY
from .photo import VERY_TALL, _decoder, decode, decode_full, preview, scale_of
from .players import PLAYERS, Feed

GLYPH_COPY = "\U000F018F"

def fit(path: str, width: int, height: int):
    """The photo decoded to fit width x height, and its own size, the right way up (a
    worker's)."""
    try:
        with Image.open(path) as image:
            w, h = image.size
            if image.getexif().get(0x0112, 1) in (5, 6, 7, 8):  # (turned a quarter)
                w, h = h, w
    except (OSError, ValueError):
        w = h = 0
    return decode(path, width, height, False), ((w, h) if w and h else None)


def fitted(size, w: float, h: float, scale: float, grow: bool) -> float:
    """px of a room w x h per pixel of a picture `size`, fitted (grow: blown up past its
    pixels, as a video is; else a small one stays one pixel to a pixel: it would only blur)."""
    k = min(max(1, w) / max(1, size[0]), max(1, h) / max(1, size[1]))
    return k if grow else min(k, 1 / scale)


STEP = 1.25          # a wheel's notch, a key's press: zoomed in or out by this much
SETTLE_MS = 250      # a video stepped to starts once it has been stayed on this long
IDLE_S = 2.5         # a playing video's controls go this long after the pointer stopped
REFIT_MS = 120       # the room settles this long before a photo is decoded again for it
DEEPEST = 4.0        # zoomed in at most this many times one to one
SHRINK = 8           # the conversation behind is drawn this many times smaller, then blurred...
SOFTEN = 4           # ...by this many of its (small) pixels
DIM = 0.72           # and this dark over it
AHEAD_MS = 200       # a photo stayed on this long has the ones either side decoded
TURN = 0.25          # a page dragged this far (of its width) goes over when let go...
FLICK = 400          # ...or flicked this fast (px/s) that way
PAGE_GAP = 24        # px between one page and the next as they slide
SWITCH = 0.55        # the one coming in this far in (of a page) becomes the one shown
CLAIM = 8            # px a press moves sideways before it is a drag (not a click)
TOLD_MS = 1300       # "Copied" and the like stay this long


class Stage(Gtk.Widget):
    """One photo, fitted to the room it has, zoomed and moved about."""

    __gtype_name__ = "MarsInboxStage"

    def __init__(self, **kw):
        super().__init__(hexpand=True, vexpand=True, overflow=Gtk.Overflow.HIDDEN, focusable=False, **kw)
        self.path = None
        self.texture = None    # fitted to the room (or a stand-in, until it is)
        self.full = None       # the photo whole, once zoomed in
        self.size = (1, 1)     # the photo's own pixels (its shape: what fits)
        self.zoom = 1.0        # 1: fitted
        self.off = [0.0, 0.0]  # its middle, from the room's middle (px)
        self.room = (0, 0)
        self.serial = 0
        self.refit_timer = 0
        self.pointer = (0.0, 0.0)
        self.fitted_path = None  # the texture is this one, decoded for the room
        # flying (the viewer opening or closing): t 0 is where `hero` is in the
        # conversation (or, with no hero, faded and a little smaller), 1 is here
        self.flying, self.t, self.hero = False, 1.0, None
        self.grow = False  # blown up to fill the room past its pixels (a video's poster, as the video is)

        scroll = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.BOTH_AXES)
        scroll.connect("scroll", self.on_scroll)
        self.add_controller(scroll)
        motion = Gtk.EventControllerMotion()
        motion.connect("motion", lambda _c, x, y: setattr(self, "pointer", (x, y)))
        self.add_controller(motion)
        pinch = Gtk.GestureZoom()
        pinch.connect("begin", lambda _g, _s: setattr(self, "pinched", self.zoom))
        pinch.connect("scale-changed", self.on_pinch)
        self.add_controller(pinch)
        drag = Gtk.GestureDrag()
        drag.connect("drag-begin", lambda _g, _x, _y: setattr(self, "dragged", list(self.off)))
        drag.connect("drag-update", self.on_drag)
        self.add_controller(drag)
        double = Gtk.GestureClick()
        double.connect("pressed", self.on_click)
        self.add_controller(double)

    # ── what it shows ──

    def show(self, path: str | None, stand_in: Gdk.Texture | None, size: tuple[int, int],
             fitted: bool = False, grow: bool = False) -> None:
        """A photo (path None: only its stand-in, until it is here), its own pixels `size`.
        fitted: the stand-in is the photo already decoded for this room (decoded ahead)."""
        self.serial += 1
        self.path, self.full = path, None
        self.texture = stand_in
        self.fitted_path = path if fitted else None
        self.grow = grow
        if size[0] > 0 and size[1] > 0:
            self.size = size
        elif stand_in is not None:
            self.size = (stand_in.get_width(), stand_in.get_height())
        self.zoom, self.off = 1.0, [0.0, 0.0]
        self.queue_draw()
        if path and not fitted:
            self.refit()

    def clear(self) -> None:
        self.serial += 1
        self.path = self.texture = self.full = self.fitted_path = None
        self.queue_draw()

    def refit(self) -> None:
        """Decode it for the room it has now."""
        if not self.path:
            return
        w, h = self.room
        if w <= 1 or h <= 1:
            return
        scale = scale_of(self)
        serial, path = self.serial, self.path

        def done(future) -> None:
            texture, size = future.result()

            def show() -> bool:
                if serial == self.serial and texture is not None:
                    self.texture, self.fitted_path = texture, path
                    if size and not self.full:
                        self.size = size
                        self.hold()
                    self.queue_draw()
                return GLib.SOURCE_REMOVE
            GLib.idle_add(show)
        _decoder.submit(fit, path, round(w * scale), round(h * scale)).add_done_callback(done)

    def want_whole(self) -> None:
        """Zoomed past what is decoded: decode it whole, once."""
        if self.full is not None or not self.path or self.texture is None:
            return
        need = self.fitted() * self.zoom * scale_of(self) * self.size[0]
        if need <= self.texture.get_width() * 1.05:
            return
        serial, path = self.serial, self.path
        self.full = False  # (asked)

        def done(future) -> None:
            texture = future.result()

            def show() -> bool:
                if serial == self.serial and texture is not None:
                    self.full = texture
                    self.size = (texture.get_width(), texture.get_height())
                    self.queue_draw()
                return GLib.SOURCE_REMOVE
            GLib.idle_add(show)
        _decoder.submit(decode_full, path).add_done_callback(done)

    # ── zoom and move ──

    def fitted(self) -> float:
        """px of the room per pixel of the photo, fitted."""
        return fitted(self.size, self.get_width(), self.get_height(), scale_of(self), self.grow)

    def drawn(self) -> Graphene.Rect:
        """Where the picture is, in the room."""
        w, h = self.get_width(), self.get_height()
        s = self.fitted() * self.zoom
        dw, dh = self.size[0] * s, self.size[1] * s
        return Graphene.Rect().init((w - dw) / 2 + self.off[0], (h - dh) / 2 + self.off[1], dw, dh)

    def deepest(self) -> float:
        one_to_one = 1 / (self.fitted() * scale_of(self))
        return max(2.0, one_to_one * DEEPEST)

    def zoom_to(self, zoom: float, x: float | None = None, y: float | None = None) -> None:
        """Zoomed to `zoom` (1: fitted), the point (x, y) of the room staying where it is."""
        zoom = min(self.deepest(), max(1.0, zoom))
        w, h = self.get_width(), self.get_height()
        x = w / 2 if x is None else x
        y = h / 2 if y is None else y
        r = zoom / self.zoom
        for i, (p, mid) in enumerate(((x, w / 2), (y, h / 2))):
            d = p - mid - self.off[i]
            self.off[i] = p - mid - d * r
        self.zoom = zoom
        self.hold()
        self.want_whole()
        self.queue_draw()

    def hold(self) -> None:
        """Kept from showing more than its own edges."""
        s = self.fitted() * self.zoom
        for i, (room, own) in enumerate(((self.get_width(), self.size[0]), (self.get_height(), self.size[1]))):
            spare = (own * s - room) / 2
            self.off[i] = 0.0 if spare <= 0 else max(-spare, min(spare, self.off[i]))

    def on_scroll(self, ctrl, dx: float, dy: float) -> bool:
        if ctrl.get_unit() == Gdk.ScrollUnit.SURFACE and self.zoom > 1.0:  # a touchpad: moves it
            self.off[0] -= dx
            self.off[1] -= dy
            self.hold()
            self.queue_draw()
            return True
        if dy:
            self.zoom_to(self.zoom * (STEP ** (-dy if ctrl.get_unit() == Gdk.ScrollUnit.WHEEL else -dy / 20)),
                         *self.pointer)
        return True

    def on_pinch(self, gesture, scale: float) -> None:
        ok, x, y = gesture.get_bounding_box_center()
        self.zoom_to(self.pinched * scale, x if ok else None, y if ok else None)

    def on_drag(self, _gesture, dx: float, dy: float) -> None:
        if self.zoom > 1.0:
            self.off = [self.dragged[0] + dx, self.dragged[1] + dy]
            self.hold()
            self.queue_draw()

    def on_click(self, gesture, presses: int, x: float, y: float) -> None:
        if presses == 2:
            one_to_one = 1 / (self.fitted() * scale_of(self))
            self.zoom_to(1.0 if self.zoom > 1.0 else max(2.0, one_to_one), x, y)

    # ── drawn ──

    def do_size_allocate(self, width: int, height: int, _baseline: int) -> None:
        grew = width > self.room[0] or height > self.room[1]
        self.room = (width, height)
        self.hold()
        if grew and self.path:
            if self.refit_timer:
                GLib.source_remove(self.refit_timer)

            def settled() -> bool:
                self.refit_timer = 0
                self.refit()
                return GLib.SOURCE_REMOVE
            self.refit_timer = GLib.timeout_add(REFIT_MS, settled)

    def fly(self, t: float, hero: Gtk.Widget | None) -> None:
        """Drawn t of the way from `hero` (its place in the conversation) to here."""
        if not self.flying:
            self.set_overflow(Gtk.Overflow.VISIBLE)  # (it comes from beyond the stage)
        self.flying, self.t, self.hero = True, t, hero
        self.queue_draw()

    def landed(self) -> None:
        self.flying, self.t, self.hero = False, 1.0, None
        self.set_overflow(Gtk.Overflow.HIDDEN)
        self.queue_draw()

    def do_snapshot(self, snap) -> None:
        texture = self.full if self.full and self.zoom > 1.0 else self.texture
        if texture is None:
            return
        w, h = self.get_width(), self.get_height()
        s = self.fitted() * self.zoom
        dw, dh = self.size[0] * s, self.size[1] * s
        at = Graphene.Rect()
        at.init((w - dw) / 2 + self.off[0], (h - dh) / 2 + self.off[1], dw, dh)
        # drawn bigger than its pixels: smooth; smaller: from the scaled-down copies
        bigger = dw * scale_of(self) > texture.get_width()
        filter = Gsk.ScalingFilter.LINEAR if bigger else Gsk.ScalingFilter.TRILINEAR
        if self.flying:
            return self.snapshot_flying(snap, texture, at, filter)
        snap.append_scaled_texture(texture, filter, at)

    def snapshot_flying(self, snap, texture, at, filter) -> None:
        t = self.t
        ok, b = self.hero.compute_bounds(self) if self.hero is not None else (False, None)
        if not ok or b.size.width < 1 or b.size.height < 1:
            # nowhere to come from or go to: faded in (or out), from a little smaller
            a = min(1.0, max(0.0, t))
            k = 0.94 + 0.06 * t
            snap.push_opacity(a)
            c = Graphene.Rect().init(at.origin.x + at.size.width * (1 - k) / 2,
                                     at.origin.y + at.size.height * (1 - k) / 2,
                                     at.size.width * k, at.size.height * k)
            snap.append_scaled_texture(texture, filter, c)
            snap.pop()
            return
        # from where it sits in its bubble (covering its place, cropped to it, rounded as
        # it is there) to here, whole; t past 1 (the spring's overshoot) carries on
        iw, ih = self.size
        k = max(b.size.width / iw, b.size.height / ih)
        cw, ch = iw * k, ih * k
        cy = b.origin.y if ih / iw > VERY_TALL else b.origin.y + (b.size.height - ch) / 2
        cover = (b.origin.x + (b.size.width - cw) / 2, cy, cw, ch)
        clip = (b.origin.x, b.origin.y, b.size.width, b.size.height)
        aim = (at.origin.x, at.origin.y, at.size.width, at.size.height)
        drawn = [p + (q - p) * t for p, q in zip(cover, aim)]
        held = [p + (q - p) * t for p, q in zip(clip, aim)]
        rounded = Gsk.RoundedRect()
        rounded.init_from_rect(Graphene.Rect().init(*held), CONTROL * max(0.0, 1 - t))
        snap.push_rounded_clip(rounded)
        snap.append_scaled_texture(texture, filter, Graphene.Rect().init(*drawn))
        snap.pop()


class Backdrop(Gtk.Widget):
    """The conversation behind the viewer, dimmed and blurred: take(widget) draws it once,
    SHRINK times smaller and blurred there (a few ms, once), and from then on it is one
    texture stretched over the window (a blur done again each frame would cost each of a
    video's frames). alpha fades it in and out with the viewer."""

    __gtype_name__ = "MarsInboxBackdrop"

    def __init__(self):
        super().__init__(hexpand=True, vexpand=True, can_target=False)
        self.texture = None
        self.alpha = 1.0
        self.behind = None
        self.taken = (0, 0)
        self.retake_timer = 0

    def take(self, widget: Gtk.Widget) -> None:
        self.behind = widget
        w, h = widget.get_width(), widget.get_height()
        native = widget.get_native()
        renderer = native.get_renderer() if native is not None else None
        self.texture = None
        if w <= 1 or h <= 1 or renderer is None:
            return
        pw, ph = math.ceil(w / SHRINK), math.ceil(h / SHRINK)
        hidden = widget.get_opacity()  # (put away under the viewer: see Viewer.step_t)
        widget.set_opacity(1.0)
        shot = Gtk.Snapshot()
        Gtk.WidgetPaintable.new(widget).snapshot(shot, w, h)
        widget.set_opacity(hidden)
        node = shot.to_node()
        if node is None:
            return
        # Drawn at its own size first, then shrunk and blurred: drawn shrunk at once, every
        # letter and photo would be made again at that size the first time (~15 ms more)
        whole = renderer.render_texture(node, Graphene.Rect().init(0, 0, w, h))
        shot = Gtk.Snapshot()
        shot.push_blur(SOFTEN)
        shot.append_scaled_texture(whole, Gsk.ScalingFilter.LINEAR, Graphene.Rect().init(0, 0, pw, ph))
        shot.pop()
        self.texture = renderer.render_texture(shot.to_node(), Graphene.Rect().init(0, 0, pw, ph))
        self.taken = (w, h)
        self.queue_draw()

    def drop(self) -> None:
        self.texture = self.behind = None
        if self.retake_timer:
            GLib.source_remove(self.retake_timer)
            self.retake_timer = 0

    def do_size_allocate(self, width: int, height: int, _baseline: int) -> None:
        # the window resized under it: drawn again once that settles
        if self.behind is None or (width, height) == self.taken:
            return
        if self.retake_timer:
            GLib.source_remove(self.retake_timer)

        def settled() -> bool:
            self.retake_timer = 0
            if self.behind is not None:
                self.take(self.behind)
            return GLib.SOURCE_REMOVE
        self.retake_timer = GLib.timeout_add(REFIT_MS, settled)

    def do_snapshot(self, snap) -> None:
        a = min(1.0, max(0.0, self.alpha))
        if a <= 0:
            return
        rect = Graphene.Rect().init(0, 0, self.get_width(), self.get_height())
        snap.push_opacity(a)
        if self.texture is not None:
            snap.append_scaled_texture(self.texture, Gsk.ScalingFilter.LINEAR, rect)
        dark = Gdk.RGBA()
        dark.parse(f"rgba(0,0,0,{DIM if self.texture is not None else 0.97})")
        snap.append_color(dark, rect)
        snap.pop()


CELL = 50   # px: a picture in the strip, square
GAP = 6
EDGE = 10   # px above and under the strip
ROUND = 8


class Strip(Gtk.Widget):
    """The conversation's photos and videos in a row under the viewer, the one shown in the
    middle, ringed: what Left and Right step to. Drawn in one go, not as a widget each
    (there may be hundreds; only the few in sight are drawn, or decoded). A click picks one
    (on_pick(id)); the wheel (or two fingers) looks along it, until the next step."""

    __gtype_name__ = "MarsInboxStrip"

    def __init__(self, on_pick, small):
        super().__init__(hexpand=True, can_target=True, css_classes=["viewer-strip"])
        self.on_pick, self.small = on_pick, small
        self.items, self.at = [], 0
        self.thumbs, self.asked = {}, set()
        self.middle = Spring.feel(GLIDE)  # the index in the middle
        self.ticker = Ticker(self, self.step_middle)
        self.hover = -1
        self.serial = 0
        click = Gtk.GestureClick()
        click.connect("released", self.on_click)
        self.add_controller(click)
        motion = Gtk.EventControllerMotion()
        motion.connect("motion", lambda _c, x, _y: self.set_hover(self.index_at(x)))
        motion.connect("leave", lambda _c: self.set_hover(-1))
        self.add_controller(motion)
        scroll = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.BOTH_AXES)
        scroll.connect("scroll", self.on_scroll)
        self.add_controller(scroll)
        self.play = self.create_pango_layout(GLYPH_PLAY)
        self.play.set_font_description(Pango.FontDescription.from_string("11px"))
        self.white = Gdk.RGBA()
        self.white.parse("white")
        self.blank = Gdk.RGBA()
        self.blank.parse("rgba(255,255,255,0.08)")
        self.shade = Gdk.RGBA()
        self.shade.parse("rgba(0,0,0,0.45)")

    def show_at(self, items: list[dict], message_id: str) -> None:
        ids = [m["id"] for m in items]
        first = not self.items
        self.items = items
        self.at = ids.index(message_id) if message_id in ids else 0
        if first:
            self.middle.jump(self.at)
        self.middle.target = self.at
        self.set_visible(len(items) > 1)
        self.ticker.run()
        self.queue_draw()

    def track(self, by: float) -> None:
        """The pictures above moved `by` (of one) toward the next: the strip with them,
        exactly (it is the same motion), not after them."""
        self.ticker.stop()
        self.middle.jump(self.at + by)
        self.queue_draw()

    def clear(self) -> None:
        self.serial += 1
        self.items, self.thumbs, self.asked = [], {}, set()
        self.ticker.stop()

    def step_middle(self, dt: float) -> bool:
        moving = self.middle.step(dt)
        self.queue_draw()
        return moving

    # ── where things are ──

    def x_of(self, i: int) -> float:
        return self.get_width() / 2 + (i - self.middle.value) * (CELL + GAP) - CELL / 2

    def index_at(self, x: float) -> int:
        i = round(self.middle.value + (x - self.get_width() / 2) / (CELL + GAP))
        return i if 0 <= i < len(self.items) and self.x_of(i) <= x <= self.x_of(i) + CELL else -1

    def set_hover(self, i: int) -> None:
        if i != self.hover:
            self.hover = i
            self.queue_draw()

    def on_click(self, _gesture, _n, x: float, _y: float) -> None:
        i = self.index_at(x)
        if i >= 0 and i != self.at:
            self.on_pick(self.items[i]["id"])

    def on_scroll(self, ctrl, dx: float, dy: float) -> bool:
        if not self.items:
            return False
        d = dx + dy
        by = d * 2 if ctrl.get_unit() == Gdk.ScrollUnit.WHEEL else d / (CELL + GAP)
        self.middle.target = min(len(self.items) - 1.0, max(0.0, self.middle.target + by))
        self.ticker.run()
        return True

    # ── its pictures ──

    def thumb(self, i: int) -> Gdk.Texture | None:
        message = self.items[i]
        key = message["id"]
        texture = self.thumbs.get(key)
        if texture is not None:
            return texture
        texture = self.small(key)  # (the conversation's own: nothing to decode)
        if texture is not None:
            self.thumbs[key] = texture
            return texture
        if key in self.asked:
            return None
        self.asked.add(key)
        path = message.get("media") if message.get("kind") == "image" else message.get("poster")
        if path:
            px, serial = round(CELL * scale_of(self)), self.serial

            def done(future) -> None:
                got = future.result()

                def show() -> bool:
                    if serial == self.serial and got is not None:
                        self.thumbs[key] = got
                        self.queue_draw()
                    return GLib.SOURCE_REMOVE
                GLib.idle_add(show)
            _decoder.submit(decode, path, px, px, True).add_done_callback(done)
        elif message.get("thumb"):
            texture = preview(message["thumb"])
            if texture is not None:
                self.thumbs[key] = texture
        return self.thumbs.get(key)

    # ── drawn ──

    def do_measure(self, orientation, _for_size):
        if orientation == Gtk.Orientation.VERTICAL:
            return CELL + 2 * EDGE, CELL + 2 * EDGE, -1, -1
        return 0, 0, -1, -1

    def do_snapshot(self, snap) -> None:
        if not self.items:
            return
        w, pitch = self.get_width(), CELL + GAP
        reach = w / 2 / pitch + 1
        first = max(0, math.floor(self.middle.value - reach))
        last = min(len(self.items) - 1, math.ceil(self.middle.value + reach))
        for i in range(first, last + 1):
            x = self.x_of(i)
            rect = Graphene.Rect().init(x, EDGE, CELL, CELL)
            rounded = Gsk.RoundedRect()
            rounded.init_from_rect(rect, ROUND)
            shown = i == self.at
            snap.push_opacity(1.0 if shown else 0.8 if i == self.hover else 0.45)
            snap.push_rounded_clip(rounded)
            texture = self.thumb(i)
            if texture is None:
                snap.append_color(self.blank, rect)
            else:
                tw, th = texture.get_width(), texture.get_height()
                k = max(CELL / tw, CELL / th)
                cover = Graphene.Rect().init(x + (CELL - tw * k) / 2, EDGE + (CELL - th * k) / 2, tw * k, th * k)
                snap.append_scaled_texture(texture, Gsk.ScalingFilter.TRILINEAR, cover)
            message = self.items[i]
            if message.get("kind") == "video" and not message.get("gif"):
                mark = Graphene.Rect().init(x + 4, EDGE + CELL - 20, 16, 16)
                dot = Gsk.RoundedRect()
                dot.init_from_rect(mark, 8)
                snap.push_rounded_clip(dot)
                snap.append_color(self.shade, mark)
                snap.pop()
                _ink, logical = self.play.get_pixel_extents()
                snap.save()
                snap.translate(Graphene.Point().init(x + 12 - logical.width / 2, EDGE + CELL - 12 - logical.height / 2))
                snap.append_layout(self.play, self.white)
                snap.restore()
            snap.pop()
            if shown:
                snap.append_border(rounded, [2, 2, 2, 2], [self.white] * 4)
            snap.pop()


def rubber(x: float, d: float) -> float:
    """x px of pull past an end, shown as less and less the further it goes (never d)."""
    return math.copysign((1 - 1 / (abs(x) * 0.55 / d + 1)) * d, x)


class Pager(Gtk.Widget):
    """The viewer's pictures as pages side by side: the one shown (its child: the photo
    or the video, live) and, as it is moved aside, the next one coming in beside it (its
    picture as it will be shown, so arriving is seamless). Two fingers sideways on a
    touchpad, or a drag, move it with them, 1:1 (and less and less past either end); let
    go past TURN of the way or flicked FLICK fast, it goes over, carrying on at the
    fingers' speed, else back. turn(by) slides one over (Left, Right); a turn still
    sliding when the next is asked for is finished at once. Not while a photo is zoomed
    in: then a drag moves the photo."""

    __gtype_name__ = "MarsInboxPager"

    def __init__(self, child: Gtk.Widget, viewer):
        super().__init__(hexpand=True, vexpand=True)
        self.child, self.viewer = child, viewer
        child.set_parent(self)
        self.p = Spring.feel(PAGE)  # the offset, in pages (+: moved right, the one before coming in)
        self.ticker = Ticker(self, self.on_step)
        self.raw = 0.0              # px the fingers have moved it (before any rubber)
        self.holding = False
        self.samples = []           # (s, raw): the last moments of a drag, for its speed
        self.scrolling = None       # this touchpad scroll: None undecided, True paging, False not
        self.drag_from = None       # (ox at claim, raw then) of a claimed drag
        self.dragged = False        # (so the release that ends a drag isn't a click)
        self.carrying = False       # (switch(): the offset is kept through the step)
        self.switched = 0
        self.neighbours = {}

        scroll = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.BOTH_AXES,
                                           propagation_phase=Gtk.PropagationPhase.CAPTURE)
        scroll.connect("scroll-begin", lambda _c: setattr(self, "scrolling", None))
        scroll.connect("scroll", self.on_scroll)
        scroll.connect("scroll-end", self.on_scroll_end)
        self.add_controller(scroll)
        drag = Gtk.GestureDrag(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        drag.connect("drag-begin", self.on_drag_begin)
        drag.connect("drag-update", self.on_drag_update)
        drag.connect("drag-end", self.on_drag_end)
        self.add_controller(drag)

    def do_dispose(self):
        if self.child is not None:
            self.child.unparent()
            self.child = None

    # ── what is where ──

    def page(self) -> float:
        return self.get_width() + PAGE_GAP

    def zoomed(self) -> bool:
        stage = self.viewer.stage
        return self.viewer.room.get_visible_child_name() == "photo" and stage.zoom > 1.0

    def neighbour(self, by: int):
        """(texture, size, grow) of the one `by` away, as it will be shown, or None."""
        if by not in self.neighbours:
            message = self.viewer.beside(by)
            if message is None:
                self.neighbours[by] = None
            else:
                texture, size, _ = self.viewer.picture_of(message)
                self.neighbours[by] = (texture, size, message.get("kind") == "video") if texture else None
        return self.neighbours[by]

    def moved(self) -> None:
        """Another one is shown: its neighbours are others."""
        self.neighbours = {}
        if not self.holding and not self.carrying:
            self.ticker.stop()
            self.p.jump(0.0)
            self.raw = 0.0
            self.queue_draw()

    def media_rect(self):
        """Where the picture (or the video, its controls too) is, in the pager."""
        viewer = self.viewer
        if viewer.room.get_visible_child_name() == "video" and viewer.picture is not None:
            picture = viewer.picture
            ok, b = picture.compute_bounds(self)
            paintable = picture.get_paintable()
            ratio = paintable.get_intrinsic_aspect_ratio() if paintable is not None else 0
            if not ok:
                return None
            if ratio > 0:
                w, h = b.size.width, b.size.height
                dw, dh = (w, w / ratio) if w / max(1, h) < ratio else (h * ratio, h)
                return Graphene.Rect().init(b.origin.x + (w - dw) / 2, b.origin.y + (h - dh) / 2, dw, dh)
            return b
        stage = viewer.stage
        if stage.texture is None:
            return None
        ok, b = stage.compute_bounds(self)
        r = stage.drawn()
        return Graphene.Rect().init(r.origin.x + b.origin.x, r.origin.y + b.origin.y, r.size.width, r.size.height) \
            if ok else None

    # ── held, let go, turned ──
    #
    # p is the offset of the one shown, in pages. Whichever way it moves, once the one
    # coming in is over half in (SWITCH), it becomes the one shown, where it already is
    # (switch(): p and the target shift by a page): the name, the count, the caption, the
    # strip's ring change then, mid-move, with the picture, not after it lands. A target
    # two pages away (a key pressed again while sliding) is gone through without a stop.

    def hold(self) -> None:
        """Fingers on it: it stops where it is (a turn still sliding is caught)."""
        self.ticker.stop()
        self.holding = True
        self.switched = 0  # pages switched while held (net)
        self.raw = self.p.value * self.page()
        self.samples = []

    def follow(self, raw: float) -> None:
        self.raw = raw
        page = self.page()
        shown = raw
        if self.neighbour(-1 if raw > 0 else 1) is None:
            shown = rubber(raw, self.get_width())
        shown = max(-page, min(page, shown))
        self.p.jump(shown / page)
        now = GLib.get_monotonic_time() / 1e6
        self.samples.append((now, raw))
        self.samples = [(t, r) for t, r in self.samples if now - t < 0.1]
        self.switch_if_over()
        self.moved_to()

    def let_go(self) -> None:
        """Over to the next one if it was moved past TURN of the way from where the fingers
        found it (or flicked that way), else back."""
        self.holding = False
        page = self.page()
        v = 0.0
        if len(self.samples) >= 2 and self.samples[-1][0] - self.samples[0][0] > 0.005:
            (t0, r0), (t1, r1) = self.samples[0], self.samples[-1]
            if GLib.get_monotonic_time() / 1e6 - t1 < 0.06:  # (held still before letting go: no flick)
                v = (r1 - r0) / (t1 - t0)
        q = self.p.value - self.switched  # (from the one the fingers found)
        go = 0
        if abs(q) > TURN and not (abs(v) > FLICK and math.copysign(1, v) != math.copysign(1, q)):
            go = round(-q) or (-1 if q > 0 else 1)
        elif abs(v) > FLICK:
            go = -1 if v > 0 else 1
        target = float(self.switched - go)  # (from the one shown now)
        if target and self.viewer.beside(-round(target)) is None:
            target = 0.0
        self.p.target = target
        self.p.speed = v / page
        self.ticker.run()

    def turn(self, by: int) -> None:
        """One over, sliding (Left, Right, the arrows on screen); again while it slides,
        one further (up to two ahead: a held key can't outrun the row), or back."""
        if self.holding:
            return
        target = max(-2.0, min(2.0, (self.p.target if self.ticker.running else 0.0) - by))
        while target and self.viewer.beside(-round(target)) is None:
            target -= math.copysign(1, target)
        self.p.target = target
        self.ticker.run()

    def switch_if_over(self) -> None:
        for by in (1, -1):
            if -self.p.value * by > SWITCH and self.viewer.beside(by) is not None:
                self.switch(by)
                return

    def switch(self, by: int) -> None:
        """The one coming in becomes the one shown, where it is."""
        self.carrying = True
        self.viewer.step_now(by)
        self.carrying = False
        page = self.page()
        self.p.value += by
        self.p.target += by
        self.raw += by * page
        self.samples = [(t, r + by * page) for t, r in self.samples]
        if self.drag_from is not None:  # (a drag counts from where it began)
            self.drag_from = (self.drag_from[0], self.drag_from[1] + by * page)
        if self.holding:
            self.switched += by

    def moved_to(self) -> None:
        """Drawn where it is now, the strip in step with it (one motion, not two)."""
        self.viewer.strip.track(-self.p.value)
        self.queue_draw()

    def on_step(self, dt: float) -> bool:
        moving = self.p.step(dt)
        self.switch_if_over()
        self.moved_to()
        return moving

    # ── fingers on a touchpad, a drag ──

    def on_scroll(self, ctrl, dx: float, dy: float) -> bool:
        if ctrl.get_unit() == Gdk.ScrollUnit.WHEEL:
            if dx and not dy:  # (a wheel tilted sideways)
                self.viewer.step(1 if dx > 0 else -1)
                return True
            return False
        if self.scrolling is None:
            self.scrolling = abs(dx) > abs(dy) and not self.zoomed() and not self.viewer.closing
            if self.scrolling:
                self.hold()
        if not self.scrolling:
            return False
        self.follow(self.raw - dx)
        return True

    def on_scroll_end(self, _ctrl) -> None:
        if self.scrolling:
            self.let_go()
        self.scrolling = None

    def on_drag_begin(self, gesture, x: float, y: float) -> None:
        self.drag_from = None
        controls = self.viewer.controls
        on_controls = False
        if controls is not None and controls.get_visible():
            ok, b = controls.compute_bounds(self)
            on_controls = ok and b.contains_point(Graphene.Point().init(x, y))
        if self.zoomed() or on_controls or self.viewer.closing:
            gesture.set_state(Gtk.EventSequenceState.DENIED)

    def on_drag_update(self, gesture, ox: float, oy: float) -> None:
        if self.drag_from is None:
            if abs(ox) < CLAIM or abs(ox) < abs(oy):
                return
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)
            self.dragged = True
            self.hold()
            self.drag_from = (ox, self.raw)
        self.follow(self.drag_from[1] + ox - self.drag_from[0])

    def on_drag_end(self, _gesture, _ox: float, _oy: float) -> None:
        if self.drag_from is not None:
            self.drag_from = None
            self.let_go()

    # ── laid out, drawn ──

    def do_measure(self, orientation, for_size):
        m = self.child.measure(orientation, for_size)
        return m[0], m[1], -1, -1

    def do_size_allocate(self, width: int, height: int, baseline: int) -> None:
        self.child.allocate(width, height, baseline, None)

    def do_snapshot(self, snap) -> None:
        page = self.page()
        off = self.p.value * page
        if abs(off) < 0.5:
            self.snapshot_child(self.child, snap)
            return
        w, h = self.get_width(), self.get_height()
        snap.push_clip(Graphene.Rect().init(0, 0, w, h))
        snap.save()
        snap.translate(Graphene.Point().init(off, 0))
        self.snapshot_child(self.child, snap)
        snap.restore()
        by = -1 if off > 0 else 1
        n = self.neighbour(by)
        if n is not None:
            texture, size, grow = n
            k = fitted(size, w, h, scale_of(self), grow)
            dw, dh = size[0] * k, size[1] * k
            at = Graphene.Rect().init(off + by * page + (w - dw) / 2, (h - dh) / 2, dw, dh)
            bigger = dw * scale_of(self) > texture.get_width()
            snap.append_scaled_texture(texture, Gsk.ScalingFilter.LINEAR if bigger else Gsk.ScalingFilter.TRILINEAR, at)
        snap.pop()


class Viewer(Gtk.Overlay):
    """Over the Inbox window; open(items, fetch, small, message_id), close().

    behind: the window's own content (drawn blurred behind it); hero_of(id): where that
    one sits in the conversation, if it is in sight (it grows out of it and goes back
    into it); on_show(id): the conversation brings it into sight (Show in chat)."""

    def __init__(self, behind: Gtk.Widget, on_closed=None, hero_of=None, on_show=None):
        super().__init__(css_classes=["viewer"], visible=False, can_target=True)
        self.behind, self.on_closed = behind, on_closed
        self.hero_of = hero_of or (lambda _id: None)
        self.on_show = on_show
        self.items, self.fetch, self.small = (lambda: []), None, (lambda _id: None)
        self.message = None
        self.video = None
        self.fetching = None  # the id being fetched for the viewer
        self.controls = None  # a video's
        self.idle_timer = 0
        self.start_timer = 0  # a video starts once it has been stayed on
        self.feed = None      # the one playing as it comes
        self.picture = None   # what a video is shown in
        self.stream = None
        self.ahead = {}       # id -> (path, texture, its size, the room): decoded for the room
        self.ahead_timer = 0
        self.told_timer = 0
        self.closing = False
        self.close_timer = 0
        self.lifted = None    # the picture in the conversation flown from (hidden meanwhile)
        self.t = Spring.feel(ENTER)  # 0: in the conversation, 1: here
        self.ticker = Ticker(self, self.step_t)
        stirred = Gtk.EventControllerMotion()
        stirred.connect("motion", lambda *_a: self.stir())
        self.add_controller(stirred)
        # a click on nothing (not the picture, not a button, a picture in the strip, the
        # caption's words or a video's controls) closes it, wherever it is
        click = Gtk.GestureClick(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        click.connect("pressed", lambda *_a: setattr(self.pager, "dragged", False))
        click.connect("released", self.on_released)
        self.add_controller(click)

        self.backdrop = Backdrop()
        self.set_child(self.backdrop)
        body = box(True)
        self.add_overlay(body)

        top = box(False, "viewer-top")
        words = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        self.who = label("", "title")
        self.when = label("", "sub")
        words.append(self.who)
        words.append(self.when)
        top.append(words)
        for glyph, tip, then in ((GLYPH_INBOX, "Show in chat", self.show_in_chat),
                                 (GLYPH_COPY, "Copy (Ctrl+C)", self.copy),
                                 (GLYPH_OPEN, "Open in an app", self.open_outside),
                                 (GLYPH_CLOSE, "Close (Escape)", self.close)):
            button = Gtk.Button(label=glyph, css_classes=["icon"], tooltip_text=tip, valign=Gtk.Align.CENTER)
            button.connect("clicked", lambda _b, then=then: then())
            top.append(button)
            if then == self.open_outside:
                self.outside = button
            elif then == self.copy:
                self.copier = button
        body.append(top)

        middle = Gtk.Overlay(vexpand=True)
        self.room = Gtk.Stack(hexpand=True, vexpand=True)
        self.stage = Stage()
        self.room.add_named(self.stage, "photo")
        self.video_holder = Gtk.Overlay(hexpand=True, vexpand=True)
        self.room.add_named(self.video_holder, "video")
        self.pager = Pager(self.room, self)
        middle.set_child(self.pager)
        self.back = Gtk.Button(label=GLYPH_BACK, css_classes=["icon", "step"], halign=Gtk.Align.START,
                               valign=Gtk.Align.CENTER, tooltip_text="Before (Left)")
        self.back.connect("clicked", lambda _b: self.step(-1))
        self.on = Gtk.Button(label=GLYPH_NEXT, css_classes=["icon", "step"], halign=Gtk.Align.END,
                             valign=Gtk.Align.CENTER, tooltip_text="After (Right)")
        self.on.connect("clicked", lambda _b: self.step(1))
        self.progress = label("", "viewer-progress", halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER,
                              visible=False, can_target=False)
        for over in (self.back, self.on, self.progress):
            middle.add_overlay(over)
        body.append(middle)
        self.caption = label("", "viewer-caption", xalign=0.5, wrap=True, visible=False, selectable=True)
        body.append(self.caption)
        self.strip = Strip(self.go, lambda key: self.small(key))
        body.append(self.strip)
        self.faded = (top, self.back, self.on, self.caption, self.strip, self.progress)

    def on_released(self, _gesture, n: int, x: float, y: float) -> None:
        if n != 1 or self.pager.dragged or self.closing or self.ticker.running:
            return
        widget = self.pick(x, y, Gtk.PickFlags.DEFAULT)
        while widget is not None and widget is not self:
            if isinstance(widget, (Gtk.Button, Gtk.MediaControls)) or widget is self.caption:
                return
            if widget is self.strip:
                ok, at = self.compute_point(self.strip, Graphene.Point().init(x, y))
                if ok and self.strip.index_at(at.x) >= 0:
                    return
                break
            widget = widget.get_parent()
        rect = self.pager.media_rect()
        ok, at = self.compute_point(self.pager, Graphene.Point().init(x, y))
        if rect is not None and ok and rect.contains_point(at):
            return
        self.close()

    # ── open, step, close ──

    def open(self, items, fetch, small, message_id: str, stream=None) -> None:
        self.items, self.fetch, self.small, self.stream = items, fetch, small, stream
        if self.close_timer:
            GLib.source_remove(self.close_timer)
            self.close_timer = 0
        if not self.get_visible() or self.closing and self.t.value < 0.05:
            self.backdrop.take(self.behind)
            self.t.jump(0.0)
        self.closing = False
        self.set_visible(True)
        self.go(message_id)
        self.t.set_feel(ENTER)
        self.fly_to(1.0)

    def close(self, now: bool = False) -> None:
        """Back into the conversation (now: at once, as the window goes)."""
        if not self.get_visible():
            return
        if now or self.message is None:
            return self.closed()
        if self.closing:
            return
        self.closing = True
        self.behind.set_opacity(1.0)
        if self.video is not None:  # (it goes back as its picture)
            self.stop_video()
            stand_in = self.small(self.message["id"])
            self.stage.show(self.message.get("poster") or None, stand_in,
                            (self.message.get("width", 0), self.message.get("height", 0)))
            self.room.set_visible_child_name("photo")
        self.t.set_feel(LEAVE)
        self.fly_to(0.0)
        # (with no frames coming, a hidden window's say, it is closed all the same)
        self.close_timer = GLib.timeout_add(LEAVE_LIMIT_MS, lambda: self.closed() and False)

    def closed(self) -> None:
        if self.close_timer:
            GLib.source_remove(self.close_timer)
            self.close_timer = 0
        if not self.get_visible():
            return
        self.ticker.stop()
        self.lift(None)
        self.pager.moved()
        self.closing = False
        self.behind.set_opacity(1.0)
        self.stop_video()
        self.stage.landed()
        self.stage.clear()
        self.strip.clear()
        self.backdrop.drop()
        self.drop_ahead()
        self.message = self.fetching = None
        self.set_visible(False)
        if self.on_closed:
            self.on_closed()

    def fly_to(self, target: float) -> None:
        self.t.target = target
        self.ticker.run()
        self.step_t(0.0)

    def step_t(self, dt: float) -> bool:
        moving = self.t.step(dt) if dt > 0 else True
        t = self.t.value
        a = min(1.0, max(0.0, t))
        self.backdrop.alpha = a
        self.backdrop.queue_draw()
        for widget in self.faded:
            widget.set_opacity(a)
        if not moving:
            self.lift(None)
            if self.closing:
                self.closed()
            else:
                self.stage.landed()
                # the conversation put away under it: the window is see-through, so
                # the conversation itself would show through the dimmed copy of it, sharp
                # (and it isn't drawn again under each of a video's frames)
                self.behind.set_opacity(0.0)
            return False
        hero = self.hero_of(self.message["id"]) if self.message is not None else None
        self.lift(hero)
        self.stage.fly(t, hero)
        return True

    def lift(self, hero: Gtk.Widget | None) -> None:
        """The picture flying is the one in the conversation, lifted out of it: its place
        there stays empty while it flies."""
        if hero is self.lifted:
            return
        if self.lifted is not None:
            self.lifted.set_opacity(1.0)
        self.lifted = hero
        if hero is not None:
            hero.set_opacity(0.0)

    def step(self, by: int) -> None:
        """To the one before or after, sliding over."""
        if self.beside(by) is not None:
            self.pager.turn(by)

    def step_now(self, by: int) -> None:
        listed = self.items()
        ids = [m["id"] for m in listed]
        if self.message is None or self.message["id"] not in ids:
            return
        i = ids.index(self.message["id"]) + by
        if 0 <= i < len(listed):
            self.go(listed[i]["id"])

    def go(self, message_id: str) -> None:
        listed = self.items()
        message = next((m for m in listed if m["id"] == message_id), None)
        if message is None:
            return self.close(now=True)
        self.stop_video()
        if self.message is not None and self.stage.fitted_path and self.stage.texture is not None:
            # (the one left, kept decoded: stepping back to it is at once)
            self.ahead[self.message["id"]] = (self.stage.fitted_path, self.stage.texture, self.stage.size,
                                              self.stage.room)
        self.message = message
        self.fetching = None
        i = listed.index(message)
        self.back.set_visible(i > 0)
        self.on.set_visible(i < len(listed) - 1)
        self.who.set_label("You" if message.get("me") else message.get("name") or "")
        when = time.strftime("%-d %b %Y, %H:%M", time.localtime(message.get("ts", 0)))
        self.when.set_label(f"{when}  ·  {i + 1} of {len(listed)}" if len(listed) > 1 else when)
        self.strip.show_at(listed, message_id)
        text = message.get("text", "")
        caption = text.split(": ", 1)[1] if ": " in text else ""
        self.caption.set_label(caption)
        self.caption.set_visible(bool(caption))
        self.outside.set_sensitive(bool(message.get("media")))
        self.copier.set_sensitive(bool(message.get("media")))
        self.progress.set_visible(False)
        self.plan_ahead()
        video = message.get("kind") == "video"
        path = (message.get("poster") if video else message.get("media")) or None
        self.pager.moved()
        self.room.set_visible_child_name("photo")
        texture, size, fitted_already = self.picture_of(message)
        self.stage.show(path, texture, size, fitted=fitted_already, grow=video)
        if video:
            # its poster now; the video itself once it has been stayed on a moment (stepping
            # through starts no player)
            self.start_timer = GLib.timeout_add(SETTLE_MS, self.start_video, message)
        elif not path:
            self.fetch_whole(message)

    def picture_of(self, message: dict):
        """What stands for it before (or instead of) its own file: its picture decoded
        ahead for this room, or the conversation's small one, or the preview it came with
        -> (texture or None, its size, decoded ahead for the room?)."""
        video = message.get("kind") == "video"
        path = (message.get("poster") if video else message.get("media")) or None
        size = (message.get("width", 0), message.get("height", 0))
        ready = self.ahead.get(message["id"])
        if ready is not None and ready[1] is not None and ready[0] == path and ready[3] == self.stage.room:
            return ready[1], ready[2], True
        stand_in = self.small(message["id"])
        if stand_in is None and message.get("thumb"):
            stand_in = preview(message["thumb"])
        if (size[0] <= 0 or size[1] <= 0) and stand_in is not None:
            size = (stand_in.get_width(), stand_in.get_height())
        return stand_in, size, False

    def beside(self, by: int):
        """The one `by` from this one (-1 before, 1 after), or None."""
        listed = self.items()
        ids = [m["id"] for m in listed]
        if self.message is None or self.message["id"] not in ids:
            return None
        i = ids.index(self.message["id"]) + by
        return listed[i] if 0 <= i < len(listed) else None

    # ── decoded ahead ──

    def plan_ahead(self) -> None:
        if self.ahead_timer:
            GLib.source_remove(self.ahead_timer)
        self.ahead_timer = GLib.timeout_add(AHEAD_MS, self.decode_ahead)

    def decode_ahead(self) -> bool:
        """Stayed on one: the ones either side decoded for the room (and only those kept)."""
        self.ahead_timer = 0
        listed = self.items()
        ids = [m["id"] for m in listed]
        if self.message is None or self.message["id"] not in ids:
            return GLib.SOURCE_REMOVE
        i = ids.index(self.message["id"])
        near = {m["id"]: m for m in listed[max(0, i - 1):i + 2] if m["id"] != self.message["id"]}
        for key in [k for k in self.ahead if k not in near]:
            del self.ahead[key]
        room = self.stage.room
        w, h = room
        if w <= 1 or h <= 1:
            return GLib.SOURCE_REMOVE
        scale = scale_of(self.stage)
        for key, message in near.items():
            video = message.get("kind") == "video"
            path = (message.get("poster") if video else message.get("media")) or None
            had = self.ahead.get(key)
            if not path or had is not None and had[0] == path and had[3] == room:
                continue
            self.ahead[key] = (path, None, None, None)  # (asked)

            def done(future, key=key, path=path) -> None:
                texture, size = future.result()

                def keep() -> bool:
                    if texture is not None and size and self.ahead.get(key, (None,))[0] == path:
                        self.ahead[key] = (path, texture, size, room)
                    return GLib.SOURCE_REMOVE
                GLib.idle_add(keep)
            _decoder.submit(fit, path, round(w * scale), round(h * scale)).add_done_callback(done)
        return GLib.SOURCE_REMOVE

    def drop_ahead(self) -> None:
        self.ahead = {}
        if self.ahead_timer:
            GLib.source_remove(self.ahead_timer)
            self.ahead_timer = 0

    # ── fetched ──

    def fetch_whole(self, message: dict) -> None:
        """Its file, fetched whole (a photo; a video that can't play as it comes)."""
        if self.fetch is None:
            return
        self.fetching = message["id"]
        self.show_progress(message["id"], 0.0)

        def got(path) -> None:
            if self.message is None or self.message["id"] != message["id"]:
                return
            self.fetching = None
            self.progress.set_visible(False)
            if path:
                self.message = dict(message, media=path)
                self.outside.set_sensitive(True)
                self.copier.set_sensitive(True)
                if message.get("kind") == "video":
                    self.play(path)
                else:
                    self.stage.show(path, self.stage.texture, self.stage.size)
            else:
                self.say_failed()
        self.fetch(message, got)

    def say_failed(self) -> None:
        self.tell("Couldn't fetch it", 0)

    def tell(self, words: str, ms: int = TOLD_MS) -> None:
        """A word over the picture (ms 0: until it is replaced)."""
        if self.told_timer:
            GLib.source_remove(self.told_timer)
            self.told_timer = 0
        self.progress.set_label(words)
        self.progress.set_visible(True)
        if ms:
            def gone() -> bool:
                self.told_timer = 0
                self.progress.set_visible(False)
                return GLib.SOURCE_REMOVE
            self.told_timer = GLib.timeout_add(ms, gone)

    def show_progress(self, message_id: str, fraction: float) -> None:
        """So much of the one fetching has come (the daemon's Progress)."""
        if self.message is None or self.message["id"] != message_id or self.fetching != message_id \
                or self.feed is not None:  # (playing as it comes: no number over it)
            return
        self.tell(f"{round(fraction * 100)}%", 0)

    # ── a video ──

    def start_video(self, message: dict) -> bool:
        """Stayed on it: play it from its file, or as it comes (where it can be checked as
        it comes), or once it is whole."""
        self.start_timer = 0
        if self.message is not message:
            return GLib.SOURCE_REMOVE
        if message.get("media"):
            self.play(message["media"])
        elif self.stream is not None and message.get("streams"):
            self.fetching = message["id"]
            self.show_progress(message["id"], 0.0)

            def got(answer) -> None:
                if self.message is not message:
                    return
                if answer is None:
                    self.fetching = None
                    return self.say_failed()
                path, whole, checked = answer
                if whole:
                    self.fetching = None
                    self.progress.set_visible(False)
                    self.message = dict(message, media=path)
                    self.outside.set_sensitive(True)
                    self.copier.set_sensitive(True)
                    self.play(path)
                elif checked:
                    self.progress.set_visible(False)
                    self.feed = Feed(path, message.get("size", 0))
                    self.play(self.feed)
                else:
                    self.fetch_whole(message)
            self.stream(message, got)
        else:
            self.fetch_whole(message)
        return GLib.SOURCE_REMOVE

    def on_checked(self, message_id: str, upto: int) -> None:
        """The daemon's Checked: so much of the one playing as it comes may be played."""
        if self.feed is not None and self.message is not None and self.message["id"] == message_id:
            self.feed.grow(upto)

    def on_failed(self, message_id: str) -> None:
        """Its fetch stopped (the daemon's Progress with nothing: a part didn't check out,
        or it couldn't come)."""
        if self.message is not None and self.message["id"] == message_id and self.fetching == message_id:
            self.fetching = None
            if self.feed is not None:
                self.feed.fail()
            self.say_failed()

    def landed(self, message: dict) -> None:
        """The daemon's Message: one of the conversation's, with its file now. The one
        playing as it came goes on from the file itself, where it was (it can seek now):
        a second player is readied on the file and takes over once it is (GTK's player,
        moved from a stream onto a file, stays where it was)."""
        if self.message is None or self.message["id"] != message["id"] or not message.get("media"):
            return
        self.fetching = None
        self.progress.set_visible(False)
        self.message = dict(self.message, media=message["media"], poster=message.get("poster", ""))
        self.outside.set_sensitive(True)
        self.copier.set_sensitive(True)
        feed, old = self.feed, self.video
        if feed is None or old is None:
            return
        self.feed = None
        taken = []

        def ready(media, _pspec) -> None:
            if taken or not media.is_prepared():
                return
            taken.append(True)
            if self.video is not old:  # (left meanwhile: it isn't wanted)
                return PLAYERS.give(media)
            media.seek(old.get_timestamp())
            self.picture.set_paintable(media)
            if self.controls is not None and self.controls.get_media_stream() is old:
                self.controls.set_media_stream(media)
            media.set_playing(old.get_playing())
            self.video = media
            PLAYERS.give(old)
            feed.stop()
        PLAYERS.take(message["media"], notify_prepared=ready)

    def play(self, source) -> None:
        """The video (a path, or a Feed: as it comes), fitted to the room (never asking the
        window for its own size), its controls under it. GTK draws its frames itself: handed
        to the compositor as they are (Gtk.GraphicsOffload), a hardware decoder's frame in
        a layout Hyprland doesn't take there (NV12, Intel's tiling) got the whole shell cut
        off ("format + modifier pair is not supported", 2026-11-13)."""
        self.stop_video(keep_feed=True)
        stream = PLAYERS.take(source.source() if isinstance(source, Feed) else source)
        self.picture = Gtk.Picture(paintable=stream, can_shrink=True, content_fit=Gtk.ContentFit.CONTAIN,
                                   hexpand=True, vexpand=True, css_classes=["video"])
        self.video_holder.set_child(self.picture)
        # over the picture, not under it: the picture fills the very place its poster did
        self.controls = Gtk.MediaControls(media_stream=stream, css_classes=["viewer-controls"],
                                          valign=Gtk.Align.END)
        self.video_holder.add_overlay(self.controls)
        self.video = stream
        # its poster stays until its first frame is here (not a blank moment in between)
        if self.stage.texture is None:
            self.show_video()
        else:
            def first(media) -> None:
                media.disconnect(handler[0])
                if media is self.video:
                    self.show_video()
            handler = [stream.connect("invalidate-contents", first)]
            GLib.timeout_add(1500, lambda: stream is self.video and self.show_video() and False)
        stream.play()
        self.stir()

    def show_video(self) -> None:
        if self.room.get_visible_child_name() != "video":
            self.room.set_visible_child_name("video")
            self.stage.clear()

    def stir(self) -> None:
        """The pointer moved: a video's controls show, until it rests a while (hidden,
        they aren't kept up to date with every frame either)."""
        if self.controls is None:
            return
        if not self.controls.get_visible():
            self.controls.set_media_stream(self.video)
            self.controls.set_visible(True)
        if self.idle_timer:
            GLib.source_remove(self.idle_timer)

        def rest() -> bool:
            self.idle_timer = 0
            if self.controls is not None and self.video is not None and self.video.get_playing():
                self.controls.set_visible(False)
                self.controls.set_media_stream(None)
            return GLib.SOURCE_REMOVE
        self.idle_timer = GLib.timeout_add(int(IDLE_S * 1000), rest)

    def stop_video(self, keep_feed: bool = False) -> None:
        if self.start_timer:
            GLib.source_remove(self.start_timer)
            self.start_timer = 0
        if not keep_feed and self.feed is not None:
            self.feed.stop()
            self.feed = None
        if self.video is None:
            return
        if self.controls is not None:
            self.controls.set_media_stream(None)
        if self.controls is not None:
            self.video_holder.remove_overlay(self.controls)
        self.video_holder.set_child(None)
        PLAYERS.give(self.video)  # (kept: see players.py)
        self.video = self.controls = self.picture = None
        if self.idle_timer:
            GLib.source_remove(self.idle_timer)
            self.idle_timer = 0

    def toggle_play(self) -> None:
        if self.video is not None:
            self.video.set_playing(not self.video.get_playing())

    def open_outside(self) -> None:
        path = (self.message or {}).get("media", "")
        if path:
            Gtk.FileLauncher.new(Gio.File.new_for_path(path)).launch(None, None, None)

    def copy(self) -> None:
        """The photo onto the clipboard (decoded whole, off the main loop); a video, as
        its file (pasted into a folder, or a message)."""
        message = self.message or {}
        path = message.get("media", "")
        if not path:
            return
        clipboard = self.get_clipboard()
        if message.get("kind") == "video":
            uri = Gio.File.new_for_path(path).get_uri()
            clipboard.set_content(Gdk.ContentProvider.new_for_bytes(
                "text/uri-list", GLib.Bytes.new(f"{uri}\r\n".encode())))
            return self.tell("Copied the video")
        key = message["id"]

        def done(future) -> None:
            texture = future.result()

            def put() -> bool:
                if texture is None:
                    self.tell("Couldn't copy it")
                else:
                    # (as a GdkTexture, which is what has its image types: png, jpeg...)
                    clipboard.set_content(Gdk.ContentProvider.new_for_value(GObject.Value(Gdk.Texture, texture)))
                    if self.message is not None and self.message["id"] == key:
                        self.tell("Copied")
                return GLib.SOURCE_REMOVE
            GLib.idle_add(put)
        _decoder.submit(decode_full, path).add_done_callback(done)

    def show_in_chat(self) -> None:
        """The conversation brought to this one, and the viewer gone back into it there
        (once the conversation has moved: a frame later)."""
        if self.message is None or self.on_show is None:
            return self.close()
        self.on_show(self.message["id"])
        GLib.timeout_add(50, lambda: self.close() and False)

    # ── keys (the window's, while it shows) ──

    def on_key(self, name: str, state=Gdk.ModifierType(0)) -> bool:
        if self.closing:
            return True
        if name in ("c", "C") and state & Gdk.ModifierType.CONTROL_MASK:
            self.copy()
        elif name == "Escape":
            self.close()
        elif name in ("Left", "Right"):
            self.step(-1 if name == "Left" else 1)
        elif name in ("Home", "End"):
            listed = self.items()
            if listed:
                self.go(listed[0 if name == "Home" else -1]["id"])
        elif name in ("plus", "equal", "KP_Add"):
            self.stage.zoom_to(self.stage.zoom * STEP)
        elif name in ("minus", "KP_Subtract"):
            self.stage.zoom_to(self.stage.zoom / STEP)
        elif name in ("0", "KP_0"):
            self.stage.zoom_to(1.0)
        elif name == "space":
            self.toggle_play()
            self.stir()
        else:
            return False
        return True
