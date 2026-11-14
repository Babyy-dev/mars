"""Clawd, Claude Code's pixel crab: the bar's icon for Claude sessions and the panel's, drawn
in the CSS color (the CSS node `clawd`) at any height, so it changes color with a CSS
transition like a glyph does.

It's drawn from a pose, on its 11 x 4 grid of cells: where its eyes look and how open they
are, how high each claw and each leg is lifted, how far it has jumped, and the z's of its
sleep. Moving it is stepping through poses, a frame at a time like the pixel art it is,
on timers: nothing runs between steps, and nothing at all while it isn't on screen.

  bar (lively=False): only now and then. Quiet: a blink every 10-16 s. Working: its legs
    shuffle every 6-9 s. hop() (a session finished), wave() (one asks you).
  panel (lively=True): a little more, still calm. Quiet: blinks, glances at the list.
    Working: a couple of steps, then stands a while. Needs you: lifts a claw now and then
    (the orange says the rest). Sleeping: eyes shut, z's rise. hop() and wave() as above,
    once each time.

A desktop set to no animations gets none of it."""

import random
from dataclasses import dataclass, replace

from gi.repository import GLib, Graphene, Gsk, Gtk

# the grid on Claude Code's 47 x 38 box
BOX_W, BOX_H = 47.0, 38.0
X0, CELL_W = 0.930769, (46.7345 - 0.930769) / 11
Y0, CELL_H = 0.938461, (37.0769 - 0.938461) / 4
LEGS = (1, 3, 7, 9)       # the columns its legs stand in
EYES = (2, 8)


@dataclass(frozen=True)
class Pose:
    eye: float = 1.0                     # how open (1: a half-cell high hole; ~0.2: shut)
    look: tuple = (0.0, 0.0)             # the eyes' shift, in cells (x, y)
    claws: tuple = (0.0, 0.0)            # each claw raised (1: reaching above its head)
    legs: tuple = (0.0, 0.0, 0.0, 0.0)   # each leg lifted (1: half a leg)
    jump: float = 0.0                    # up off the ground, as a part of its height
    z: int = -1                          # sleeping: which z is rising (-1: none)


REST = Pose()
SHUT = 0.2

# steps: (pose, ms)
BLINK = [(Pose(eye=SHUT), 110)]
SHUFFLE = [(Pose(legs=(1, 0, 1, 0)), 140), (Pose(legs=(0, 1, 0, 1)), 140), (Pose(legs=(1, 0, 1, 0)), 140)]
WALK = [(Pose(legs=(1, 0, 1, 0)), 200), (Pose(legs=(0, 1, 0, 1)), 200)]
NUDGE = [(Pose(claws=(0, 0.5)), 450)]
HOP = (0.10, 0.19, 0.25, 0.27, 0.25, 0.19, 0.10, 0.0)  # its height, each 40 ms
HOP_MS = 40
SLEEP = [(Pose(eye=SHUT, z=0), 500), (Pose(eye=SHUT, z=1), 500), (Pose(eye=SHUT, z=2), 500),
         (Pose(eye=SHUT), 1300)]


class Clawd(Gtk.Widget):
    __gtype_name__ = "MarsClaudeClawd"

    def __init__(self, height: int = 12, lively: bool = False, headroom: float = 0.0, **kw):
        """headroom: room above it, as a part of its height (for its z's, where nothing may
        draw outside it: in a scrolled list)."""
        super().__init__(**kw)
        self.height = height
        self.lively = lively
        self.headroom = headroom
        self.mode = "quiet"
        self.pose = REST
        self.steps: list = []
        self.timer = 0
        self.paths: dict = {}
        self.connect("map", lambda _w: self.idle())
        self.connect("unmap", lambda _w: self.stop())

    # ── drawing ──

    def do_get_request_mode(self):
        return Gtk.SizeRequestMode.CONSTANT_SIZE

    def do_measure(self, orientation, _for_size):
        if orientation == Gtk.Orientation.HORIZONTAL:
            n = round(self.height * BOX_W / BOX_H)
        else:
            n = round(self.height * (1 + self.headroom))
        return n, n, -1, -1

    def do_snapshot(self, snap) -> None:
        # drawn at its own size, centred in whatever room it's given (a bar is taller)
        w, h = self.get_width(), self.get_height()
        body_h = self.height
        box_h = self.height * (1 + self.headroom)
        scale = min(round(self.height * BOX_W / BOX_H) / BOX_W, body_h / BOX_H)
        color = self.get_color()
        p = self.pose
        snap.save()
        snap.translate(Graphene.Point().init(round((w - BOX_W * scale) / 2),
                                             round((h + box_h) / 2 - BOX_H * scale) - p.jump * body_h))
        snap.scale(scale, scale)
        snap.append_fill(self.path(p), Gsk.FillRule.EVEN_ODD, color)
        for rise in range(p.z + 1):  # each z fainter as it rises away
            c = color.copy()
            c.alpha *= (1.0, 0.6, 0.3)[rise]
            snap.append_fill(z_path(rise), Gsk.FillRule.WINDING, c)
        snap.restore()

    def path(self, p: Pose) -> Gsk.Path:
        key = (p.eye, p.look, p.claws, p.legs)
        path = self.paths.get(key)
        if path is None:
            if len(self.paths) > 32:
                self.paths.clear()
            path = self.paths[key] = crab(p)
        return path

    # ── moving ──

    def set_mode(self, mode: str) -> None:
        """quiet, working, needs, or sleeping: what it does between the things it's told."""
        if mode == self.mode:
            return
        self.mode = mode
        if self.get_mapped() and not self.steps:
            self.idle()

    def hop(self) -> None:
        """A jump (a session just finished)."""
        self.act([(replace(self.base(), jump=j), HOP_MS) for j in HOP])

    def wave(self) -> None:
        """Both claws up twice, jumping (a session asks you)."""
        up, down = replace(self.base(), claws=(1, 1)), replace(self.base(), claws=(0, 0))
        hop = [(replace(up if i % 4 < 2 else down, jump=j), HOP_MS) for i, j in enumerate(HOP)]
        self.act(hop + [(up, 160), (down, 160), (up, 160)])

    def act(self, steps: list) -> None:
        if not self.get_mapped() or not animations():
            return
        self.play(steps)

    def base(self) -> Pose:
        return replace(REST, eye=SHUT) if self.mode == "sleeping" else REST

    def play(self, steps: list) -> None:
        self.cancel()
        self.steps = list(steps)
        self.next_step()

    def next_step(self) -> bool:
        self.timer = 0
        if not self.steps:
            self.show(self.base())
            self.idle()
            return GLib.SOURCE_REMOVE
        pose, ms = self.steps.pop(0)
        self.show(pose)
        self.timer = GLib.timeout_add(ms, self.next_step)
        return GLib.SOURCE_REMOVE

    def idle(self) -> None:
        """What it does next of itself, after a while."""
        self.cancel()
        self.show(self.base())
        if not self.get_mapped() or not animations():
            return
        mode = self.mode
        if self.lively:
            if mode == "working":
                self.later(random.uniform(2000, 4000), WALK)
            elif mode == "needs":
                self.later(random.uniform(4000, 7000), NUDGE if random.random() < 0.6 else BLINK)
            elif mode == "sleeping":
                self.later(600, SLEEP)
            elif random.random() < 0.3:
                look = random.choice(((0, 0.25), (0.25, 0.1), (-0.25, 0.1)))
                self.later(random.uniform(2500, 5000), [(Pose(look=look), 1400)])
            else:
                self.later(random.uniform(2500, 5000), BLINK)
        elif mode == "working" and random.random() < 0.75:
            self.later(random.uniform(6000, 9000), SHUFFLE)
        else:
            self.later(random.uniform(10000, 16000), BLINK)

    def later(self, ms: float, steps: list) -> None:
        def go():
            self.timer = 0
            self.play(steps)
            return GLib.SOURCE_REMOVE
        self.timer = GLib.timeout_add(int(ms), go)

    def show(self, pose: Pose) -> None:
        if pose != self.pose:
            self.pose = pose
            self.queue_draw()

    def cancel(self) -> None:
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0
        self.steps = []

    def stop(self) -> None:
        self.cancel()
        self.pose = self.base()


Clawd.set_css_name("clawd")


def animations() -> bool:
    settings = Gtk.Settings.get_default()
    return settings is None or settings.props.gtk_enable_animations


def cells(b: Gsk.PathBuilder, x0: float, y0: float, x1: float, y1: float) -> None:
    b.add_rect(Graphene.Rect().init(X0 + x0 * CELL_W, Y0 + y0 * CELL_H, (x1 - x0) * CELL_W, (y1 - y0) * CELL_H))


def crab(p: Pose) -> Gsk.Path:
    """Its body with the eyes cut out (even-odd), claws on its sides, legs under it."""
    b = Gsk.PathBuilder.new()
    cells(b, 1, 0, 10, 3)
    hole = 0.5 * p.eye
    dx, dy = p.look
    for col in EYES:
        cells(b, col + dx, 1.5 + dy - hole, col + 1 + dx, 1.5 + dy)
    left, right = p.claws  # a raised claw reaches up from its side
    cells(b, 0, 1 - 1.5 * left, 1, 2)
    cells(b, 10, 1 - 1.5 * right, 11, 2)
    for col, lift in zip(LEGS, p.legs):
        cells(b, col, 3, col + 1, 4 - 0.5 * lift)
    return b.to_path()


_z = {}


Z_PIXEL = 2.5  # a z's pixel, square, on the 47 x 38 box
Z = ((0, 0), (1, 0), (2, 0), (3, 0), (2, 1), (1, 2), (0, 3), (1, 3), (2, 3), (3, 3))


def z_path(rise: int) -> Gsk.Path:
    """A little pixel z over its right side, risen `rise` steps (up and away)."""
    path = _z.get(rise)
    if path is None:
        b = Gsk.PathBuilder.new()
        x, y = 34.0 + 8.0 * rise, -15.0 - 12.0 * rise
        for cx, cy in Z:
            b.add_rect(Graphene.Rect().init(x + cx * Z_PIXEL, y + cy * Z_PIXEL, Z_PIXEL, Z_PIXEL))
        path = _z[rise] = b.to_path()
    return path
