"""Marquee: one line of text that, when it's wider than it may be, scrolls through itself
(a pause at the start, one pass, the start again), its edges fading out where text runs
past them. Text that fits just sits.

It scrolls only while set_running(True) (the bar's title: while the song plays) and it's
on screen; at rest nothing runs. A constant SPEED reads as text moving past (a spring
wouldn't), so this is the one motion that isn't on a Ticker: it steps one device pixel at
a time, on a timer at the rate that takes (~35 a second), never faster. Each step is a
whole pixel, so the text stays sharp, and a frame is drawn only when the text has moved.
Measured on the bar: redrawn at the display's 60 frames a second it cost the host ~7% of a
core and Hyprland ~5%; stepping it costs ~1.3% (PLAN.md, "The bar")."""

import time

from gi.repository import Gdk, GLib, Graphene, Gsk, Gtk

SPEED = 28        # px/s
PAUSE_MS = 2600   # at the start, before each pass (long enough to read the start)
GAP = 36          # px between the end of the text and its start coming round again
FADE = 14         # px of fade at an edge text runs past


class Marquee(Gtk.Widget):
    __gtype_name__ = "MarsMarquee"

    def __init__(self, max_width: int, **kw):
        super().__init__(**kw)
        self.max_width = max_width
        self.layout = self.create_pango_layout("")
        self.text = ""
        self.offset = 0.0      # px the text has moved left, a whole device pixel at a time
        self.running = False
        self.pause = 0
        self.timer = 0         # stepping
        self.began = 0.0       # when this pass started (monotonic s)
        self.connect("map", lambda _w: self.sync())
        self.connect("unmap", lambda _w: self.sync())
        self.connect("destroy", lambda _w: (self.stop_steps(), self.cancel_pause()))

    # ── what it shows ──

    def set_text(self, text: str) -> None:
        if text == self.text:
            return
        self.text = text
        self.layout = self.create_pango_layout(text)
        self.restart()
        self.queue_resize()

    def set_running(self, running: bool) -> None:
        if running != self.running:
            self.running = running
            self.sync()

    def text_width(self) -> int:
        return self.layout.get_pixel_size()[0]

    def overflows(self) -> bool:
        return self.text_width() > self.max_width

    # ── motion ──

    def restart(self) -> None:
        """Back to the start, and the pause before the next pass."""
        self.offset = 0.0
        self.stop_steps()
        self.cancel_pause()
        self.sync()
        self.queue_draw()

    def sync(self) -> None:
        wanted = self.running and self.get_mapped() and self.overflows()
        if not wanted:
            self.cancel_pause()
            if self.offset == 0.0:
                self.stop_steps()
            # mid-pass, it finishes the pass and stops at the start (step() checks)
            return
        if not self.timer and not self.pause:
            self.pause = GLib.timeout_add(PAUSE_MS, self.go)

    def cancel_pause(self) -> None:
        if self.pause:
            GLib.source_remove(self.pause)
            self.pause = 0

    def stop_steps(self) -> None:
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0

    def pixel(self) -> float:
        """One device pixel, in px (0.625 at a 1.6 scale)."""
        native = self.get_native()
        surface = native.get_surface() if native else None
        return 1 / (surface.get_scale() if surface else self.get_scale_factor() or 1)

    def go(self) -> bool:
        self.pause = 0
        self.began = time.monotonic()
        self.timer = GLib.timeout_add(max(1, round(1000 * self.pixel() / SPEED)), self.step)
        return GLib.SOURCE_REMOVE

    def step(self) -> bool:
        px = self.pixel()
        # from the clock, not by counting steps: a late timer doesn't slow the text down
        offset = int((time.monotonic() - self.began) * SPEED / px) * px
        if offset >= self.text_width() + GAP:  # round to the start again
            self.offset = 0.0
            self.timer = 0
            self.queue_draw()
            self.sync()  # the next pause, if it's still running
            return GLib.SOURCE_REMOVE
        if offset != self.offset:
            self.offset = offset
            self.queue_draw()
        return GLib.SOURCE_CONTINUE

    # ── GTK ──

    def do_measure(self, orientation, _for_size):
        w, h = self.layout.get_pixel_size()
        if orientation == Gtk.Orientation.HORIZONTAL:
            n = min(w, self.max_width)
            return n, n, -1, -1
        baseline = self.layout.get_baseline() // 1024
        return h, h, baseline, baseline

    def do_css_changed(self, change):
        Gtk.Widget.do_css_changed(self, change)
        self.layout = self.create_pango_layout(self.text)  # the font may have changed
        self.queue_resize()

    def do_snapshot(self, snap) -> None:
        w, h = self.get_width(), self.get_height()
        th = self.layout.get_pixel_size()[1]
        y = (h - th) / 2
        color = self.get_color()
        if not self.overflows():
            snap.save()
            snap.translate(Graphene.Point().init(0, y))
            snap.append_layout(self.layout, color)
            snap.restore()
            return
        # the edges fade out: the text is drawn through a mask that is clear at an edge text
        # runs past (the left only once it has moved), so whatever is behind shows (a
        # hover's tint too; a gradient painted over in the bar's color showed as a block)
        snap.push_mask(Gsk.MaskMode.ALPHA)
        snap.append_linear_gradient(Graphene.Rect().init(0, 0, w, h), Graphene.Point().init(0, 0),
                                    Graphene.Point().init(w, 0), self.stops(w))
        snap.pop()
        snap.push_clip(Graphene.Rect().init(0, 0, w, h))
        span = self.text_width() + GAP
        for x in (-self.offset, -self.offset + span):
            if x < w:
                snap.save()
                snap.translate(Graphene.Point().init(x, y))
                snap.append_layout(self.layout, color)
                snap.restore()
        snap.pop()
        snap.pop()

    def stops(self, w: float):
        edge = min(0.5, FADE / max(1.0, w))
        out = []
        for at, alpha in ((0.0, 0.0 if self.offset > 0 else 1.0), (edge, 1.0), (1 - edge, 1.0), (1.0, 0.0)):
            stop = Gsk.ColorStop()
            stop.offset = at
            stop.color = Gdk.RGBA(red=0, green=0, blue=0, alpha=alpha)
            out.append(stop)
        return out
