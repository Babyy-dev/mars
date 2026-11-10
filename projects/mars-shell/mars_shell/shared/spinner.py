"""Spinner: the panels' "working on it" arc, a drop-in for Gtk.Spinner (set_spinning,
spinning=, the CSS node name `spinner`, so shared/rows.py's size and colour apply).

Why not Gtk.Spinner: since GTK 4.20 it is an animated SVG with its own clock, and the
picture Presence renders of a panel while it springs in (shared/motion.py) advances that
clock off the frame clock; the SVG then sees time go backward ("gtk_svg_advance: time
went backward") and stops for good, so a spinner that was there as the panel opened sat
frozen. This one is a stroked arc turned on the frame clock (motion.Ticker), only while
it is spinning and on screen."""

import math

from gi.repository import Graphene, Gsk, Gtk

from .motion import Ticker

TURN_S = 0.9     # one full turn
SWEEP = 0.75     # how much of the circle the arc covers
LINE = 1.75      # px


class Spinner(Gtk.Widget):
    __gtype_name__ = "MarsSpinner"

    def __init__(self, spinning: bool = False, **kw):
        super().__init__(**kw)
        self.spinning = False
        self.ticker = Ticker(self, self.on_step)
        self.angle = 0.0
        self.path = None  # (size, Gsk.Path), rebuilt when the size changes
        self.connect("map", lambda _w: self.sync())
        self.connect("unmap", lambda _w: self.sync())
        self.set_spinning(spinning)

    def set_spinning(self, spinning: bool) -> None:
        self.spinning = bool(spinning)
        self.sync()

    def get_spinning(self) -> bool:
        return self.spinning

    def sync(self) -> None:
        want = self.spinning and self.get_mapped()
        if want:
            self.ticker.run()
        else:
            self.ticker.stop()
        self.queue_draw()

    def on_step(self, dt) -> bool:
        self.angle = (self.angle + dt / TURN_S * 360.0) % 360.0
        self.queue_draw()
        return True  # turns for as long as it spins (sync() stops it)

    def arc(self, size: float):
        if self.path is None or self.path[0] != size:
            r = size / 2 - LINE / 2
            c = size / 2
            end = 2 * math.pi * SWEEP
            b = Gsk.PathBuilder.new()
            b.move_to(c + r, c)
            b.svg_arc_to(r, r, 0, SWEEP > 0.5, True, c + r * math.cos(end), c + r * math.sin(end))
            self.path = (size, b.to_path())
        return self.path[1]

    def do_snapshot(self, snap) -> None:
        if not self.spinning:
            return
        w, h = self.get_width(), self.get_height()
        size = min(w, h)
        if size <= LINE:
            return
        stroke = Gsk.Stroke.new(LINE)
        stroke.set_line_cap(Gsk.LineCap.ROUND)
        snap.save()
        snap.translate(Graphene.Point().init(w / 2, h / 2))
        snap.rotate(self.angle)
        snap.translate(Graphene.Point().init(-size / 2, -size / 2))
        snap.append_stroke(self.arc(size), stroke, self.get_color())
        snap.restore()


Spinner.set_css_name("spinner")
