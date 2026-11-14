"""Loader: a "this will take a while" mark, bigger and friendlier than Spinner's arc
(spinner.py is for a row's small "working on it"; this is for a sheet that is only about
waiting, the setup overlay).

Three dots hop in a wave, each on its own POP spring, so they land with a little bounce.
finish(ok) ends it: the dots stop, gather into the middle and fade, and a mark draws itself
in their place, a check (ok) or a "!" (not), popping up as it does. reset() starts the
hopping again. Everything runs on the frame clock (motion.Ticker), only while something
moves and it's on screen. small=True: the same dots, small and close, hopping lower, for a
line of text's height (someone typing, in the Inbox). Colors come from CSS (`loader`, and `loader.failed` once
finish(False)): the dots and the mark are the widget's color."""

import math

from gi.repository import Graphene, Gsk, Gtk

from .motion import Ticker
from .spring import GLIDE, POP, Spring

DOT = 4.5          # px, a dot's radius
SPACING = 15       # px between the dots' centers
HOP = 11           # px a dot rises
PERIOD = 1.1       # s for the wave to come round again
STAGGER = 0.14     # s between one dot's hop and the next one's
UP = 0.17          # s a dot is pulled up before it falls back
MARK = 30          # px, the mark's size
LINE = 3.25        # px, the mark's stroke


class Loader(Gtk.Widget):
    __gtype_name__ = "MarsLoader"

    def __init__(self, small: bool = False, **kw):
        super().__init__(**kw)
        # (small: a line's height, no room kept for the mark)
        self.dot, self.spacing, self.hop = (2.6, 8.0, 4.0) if small else (DOT, SPACING, HOP)
        size = (int(self.spacing * 2 + self.dot * 2 + 6), int(self.dot * 2 + self.hop + 6)) if small else \
            (int(SPACING * 2 + DOT * 2 + 8), int(MARK + HOP + 8))
        self.set_size_request(*size)
        self.ticker = Ticker(self, self.on_step)
        self.hops = [Spring.feel(POP) for _ in range(3)]
        self.spread = Spring.feel(GLIDE, 1.0)  # 1: dots side by side, 0: gathered
        self.mark = Spring.feel(GLIDE, 0.0)    # how much of the mark is drawn
        self.pop = Spring.feel(POP, 1.0)       # the mark's scale
        self.t = 0.0
        self.hopping = True
        self.ok = True
        self.connect("map", lambda _w: self.ticker.run())
        self.connect("unmap", lambda _w: self.ticker.stop())

    def reset(self) -> None:
        """Back to hopping dots, at once (a new run)."""
        self.hopping, self.ok, self.t = True, True, 0.0
        self.remove_css_class("failed")
        self.spread.jump(1.0)
        self.mark.jump(0.0)
        self.pop.jump(1.0)
        for hop in self.hops:
            hop.jump(0.0)
        self.wake()

    def finish(self, ok: bool) -> None:
        """Stop, gather the dots, draw a check (ok) or a "!"."""
        if not self.hopping:
            return
        self.hopping, self.ok = False, ok
        if not ok:
            self.add_css_class("failed")
        for hop in self.hops:
            hop.target = 0.0
        self.spread.target = 0.0
        self.wake()

    @property
    def finished(self) -> bool:
        return not self.hopping

    def wake(self) -> None:
        if self.get_mapped():
            self.ticker.run()
        self.queue_draw()

    def on_step(self, dt) -> bool:
        moving = False
        if self.hopping:
            self.t += dt
            for i, hop in enumerate(self.hops):
                phase = (self.t - i * STAGGER) % PERIOD
                hop.target = -self.hop if phase < UP else 0.0
            moving = True
        elif self.spread.value < 0.25 and self.mark.target == 0.0:
            # gathered enough: the mark takes over, popping up from small
            self.mark.target = 1.0
            self.pop.jump(0.55)
            self.pop.target = 1.0
        for spring in (*self.hops, self.spread, self.mark, self.pop):
            moving |= spring.step(dt)
        self.queue_draw()
        return moving

    # ── drawing ──

    def do_snapshot(self, snap) -> None:
        w, h = self.get_width(), self.get_height()
        color = self.get_color()
        cx, cy = w / 2, h / 2 + self.hop / 2
        dots = max(0.0, 1.0 - self.mark.value * 1.6)  # the dots fade as the mark draws
        if dots > 0:
            fill = color.copy()
            fill.alpha *= dots
            b = Gsk.PathBuilder.new()
            for i, hop in enumerate(self.hops):
                lift = -hop.value / self.hop  # 0 resting, 1 at the top
                r = self.dot * (1 + 0.12 * lift) * (0.6 + 0.4 * dots)
                b.add_circle(Graphene.Point().init(cx + (i - 1) * self.spacing * self.spread.value, cy + hop.value), r)
            snap.append_fill(b.to_path(), Gsk.FillRule.WINDING, fill)
        if self.mark.value > 0.01:
            snap.save()
            snap.translate(Graphene.Point().init(cx, h / 2))
            snap.scale(self.pop.value, self.pop.value)
            self.draw_mark(snap, color, min(1.0, self.mark.value))
            snap.restore()

    def draw_mark(self, snap, color, p: float) -> None:
        stroke = Gsk.Stroke.new(LINE)
        stroke.set_line_cap(Gsk.LineCap.ROUND)
        stroke.set_line_join(Gsk.LineJoin.ROUND)
        s = MARK
        if self.ok:
            line = [(-0.36 * s, 0.02 * s), (-0.11 * s, 0.27 * s), (0.38 * s, -0.25 * s)]
            snap.append_stroke(partial(line, p), stroke, color)
            return
        # "!": the stroke draws down, then the dot lands under it
        snap.append_stroke(partial([(0, -0.42 * s), (0, 0.12 * s)], min(1.0, p / 0.75)), stroke, color)
        if p > 0.75:
            b = Gsk.PathBuilder.new()
            b.add_circle(Graphene.Point().init(0, 0.38 * s), LINE * 0.62 * min(1.0, (p - 0.75) / 0.2))
            snap.append_fill(b.to_path(), Gsk.FillRule.WINDING, color)


def partial(points, p: float):
    """The polyline through `points`, drawn the first p (0..1) of its length."""
    lengths = [math.dist(a, b) for a, b in zip(points, points[1:])]
    left = sum(lengths) * max(0.0, min(1.0, p))
    b = Gsk.PathBuilder.new()
    b.move_to(*points[0])
    for (x0, y0), (x1, y1), n in zip(points, points[1:], lengths):
        if left >= n:
            b.line_to(x1, y1)
            left -= n
            continue
        f = left / n if n else 0
        b.line_to(x0 + (x1 - x0) * f, y0 + (y1 - y0) * f)
        break
    return b.to_path()


Loader.set_css_name("loader")
