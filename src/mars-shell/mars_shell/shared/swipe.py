"""Swiping something away: a card follows the fingers sideways (two on the touchpad, or
a press and drag with the mouse, or a touch) and fades as it goes. Let go far enough out,
or flick it, and it flies off that way and is gone; short of that it springs back.

    card = Swipe(box, on_away=lambda: dismiss(note))
    card = Swipe(box, on_away=..., collapse=True)   # in a list: its room closes up after
    card = Swipe(box, on_away=..., ways=(-1,))      # only leftward (off a screen edge)

- the first few px of a gesture pick its axis: up and down goes on to the list's scroller
  as if this weren't here, sideways is the swipe
- a drag that moved claims the press, so it isn't also a click (`dragged` says so, for a
  click handler on this widget itself)
- a way it can't go stretches a little and comes back, like a list's end
- nothing ticks at rest; it's drawn shifted (a snapshot transform), so nothing is laid out
  again while it moves, except its height as it collapses
"""

import math
import time

from gi.repository import Gdk, GLib, Graphene, Gtk

from .motion import Ticker
from .spring import GLIDE, LEAVE, STRETCH, Spring

AWAY_SHARE = 0.35  # let go this share of its width out and it goes
FLICK = 500        # px/s: let go moving outward at least this fast and it goes, however far
AXIS_PX = 6        # px of travel that picks the gesture's axis
LET_GO_MS = 200    # touchpad: no events for this long lets go (if no scroll-end comes)
SPEED_MS = 80      # the speed at let-go is taken over this last stretch of moves
BLOCKED = 24       # px a way it can't go stretches at most


class Swipe(Gtk.Widget):
    __gtype_name__ = "MarsShellSwipe"

    def __init__(self, child: Gtk.Widget, on_away, collapse: bool = False, ways=(-1, 1), **kw):
        # a card takes its row's whole width. Said here: a Python widget can't pass its
        # child's expand up (compute_expand's out-args come through as bare pointers), so
        # in a horizontal box (a toast's holder) it shrank to its text and wrapped it
        kw.setdefault("hexpand", True)
        super().__init__(css_classes=["swipe"], **kw)
        child.set_parent(self)
        self.child = child
        self.on_away, self.collapse, self.ways = on_away, collapse, ways
        self.x = Spring.feel(STRETCH, 0.0)
        self.fold = Spring.feel(GLIDE, 1.0)  # share of its height kept (collapse)
        self.ticker = Ticker(self, self.on_step)
        self.axis = None          # "x" or "y" once the gesture picked one
        self.travel = [0.0, 0.0]  # before it did
        self.raw = 0.0            # how far the fingers went sideways (x before any stretch)
        self.samples = []         # (time, raw) of the last moves
        self.going = 0            # -1 / 1 flying off that way
        self.gone = False         # off, and on_away called
        self.dragged = False      # the last press moved it
        self.let_go_timer = 0

        scroll = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.BOTH_AXES)
        scroll.connect("scroll", self.on_scroll)
        scroll.connect("scroll-end", lambda _c: self.let_go())
        self.add_controller(scroll)
        drag = Gtk.GestureDrag(button=Gdk.BUTTON_PRIMARY)
        drag.connect("drag-begin", self.on_drag_begin)
        drag.connect("drag-update", self.on_drag_update)
        drag.connect("drag-end", lambda *_: self.let_go())
        drag.connect("cancel", lambda *_: self.let_go())
        self.add_controller(drag)
        self.connect("unmap", lambda _w: self.settle())

    def do_dispose(self):
        self.ticker.stop()
        self.drop_timer()
        if self.child is not None:
            self.child.unparent()
            self.child = None

    # ── input ──

    def pick_axis(self, dx: float, dy: float) -> str | None:
        if self.axis is None:
            self.travel[0] += dx
            self.travel[1] += dy
            if math.hypot(*self.travel) >= AXIS_PX:
                self.axis = "x" if abs(self.travel[0]) > abs(self.travel[1]) else "y"
        return self.axis

    def on_scroll(self, ctrl, dx: float, dy: float) -> bool:
        if self.going or ctrl.get_unit() != Gdk.ScrollUnit.SURFACE:
            return False  # a wheel: steps, nothing to follow
        if self.pick_axis(dx, dy) != "x":
            return False
        self.follow(self.raw - dx)  # (dx is the content's way: the fingers went the other)
        self.drop_timer()
        self.let_go_timer = GLib.timeout_add(LET_GO_MS, self.let_go)
        return True

    def on_drag_begin(self, _gesture, _x, _y):
        self.dragged = False
        self.axis, self.travel = None, [0.0, 0.0]
        self.drag_from = 0.0

    def on_drag_update(self, gesture, ox: float, oy: float):
        if self.going:
            return
        if self.axis is None:
            self.travel = [0.0, 0.0]
            if self.pick_axis(ox, oy) is None:
                return
            if self.axis == "y":
                gesture.set_state(Gtk.EventSequenceState.DENIED)
                return
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)  # not a click any more
            self.dragged = True
            self.drag_from = ox - self.raw
        if self.axis == "x":
            self.follow(ox - self.drag_from)

    def follow(self, raw: float):
        self.ticker.stop()
        self.raw = raw
        now = time.monotonic()
        self.samples = [s for s in self.samples if now - s[0] < SPEED_MS / 1000] + [(now, raw)]
        self.x.jump(self.shown(raw))
        self.queue_draw()

    def shown(self, raw: float) -> float:
        """Where it's drawn for the fingers at raw: with them, or stretched a little the way
        it can't go."""
        if math.copysign(1, raw) in self.ways:
            return raw
        return math.copysign(BLOCKED * (1 - 1 / (abs(raw) / (2 * BLOCKED) + 1)), raw)

    def drop_timer(self):
        if self.let_go_timer:
            GLib.source_remove(self.let_go_timer)
            self.let_go_timer = 0

    def let_go(self) -> bool:
        self.drop_timer()
        picked, self.axis, self.travel = self.axis, None, [0.0, 0.0]
        if picked != "x" or self.going:
            return GLib.SOURCE_REMOVE
        speed = 0.0
        if len(self.samples) > 1 and time.monotonic() - self.samples[-1][0] < SPEED_MS / 1000:
            (t0, x0), (t1, x1) = self.samples[0], self.samples[-1]
            speed = (x1 - x0) / max(t1 - t0, 1e-3)
        self.samples = []
        way = math.copysign(1, self.raw) if self.raw else math.copysign(1, speed)
        out = speed * way  # px/s outward
        far = abs(self.raw) > AWAY_SHARE * max(1, self.get_width())
        if way in self.ways and (out > FLICK or (far and out > -FLICK)):
            self.going = int(way)
            self.x.set_feel(LEAVE)
            self.x.target = way * self.get_width() * 1.05
        else:
            self.x.set_feel(STRETCH)
            self.x.target = 0.0
        self.x.speed = speed if way in self.ways else 0.0
        self.raw = 0.0
        self.ticker.run()
        self.queue_draw()  # (a frame with something new in it: else the compositor may send none)
        return GLib.SOURCE_REMOVE

    # ── motion ──

    def on_step(self, dt) -> bool:
        moving = self.x.step(dt)
        if self.going:
            if abs(self.x.value) >= self.get_width():  # off (and faded out): no need to finish
                self.x.jump(self.x.target)
                moving = False
            if not moving:
                if self.collapse:
                    self.fold.target = 0.0
                    self.fold.step(dt)
                    self.queue_resize()
                if not self.collapse or self.fold.value < 0.01:
                    self.away()
                    return False
                return True
        self.queue_draw()
        return moving

    def away(self):
        if not self.gone:
            self.gone = True
            self.fold.jump(0.0)
            self.queue_resize()
            self.on_away()

    def settle(self):
        """Where it's going, at once (hidden mid-way: no frames to finish on)."""
        self.ticker.stop()
        self.drop_timer()
        self.axis, self.travel, self.raw, self.samples = None, [0.0, 0.0], 0.0, []
        if self.going:
            self.away()
        else:
            self.x.jump(0.0)

    # ── layout and drawing ──

    def do_get_request_mode(self):
        return self.child.get_request_mode()  # (wrapped text: its height follows its width)

    def do_measure(self, orientation, for_size):
        low, natural, _, _ = self.child.measure(orientation, for_size)
        if orientation == Gtk.Orientation.VERTICAL and self.fold.value < 1:
            low = natural = max(0, round(natural * self.fold.value))
        return low, natural, -1, -1

    def do_size_allocate(self, width, height, baseline):
        natural = self.child.measure(Gtk.Orientation.VERTICAL, width)[1]
        self.child.allocate(width, max(height, natural), -1, None)

    def do_snapshot(self, snap):
        x = self.x.value
        if abs(x) < 0.01:
            self.snapshot_child(self.child, snap)
            return
        alpha = max(0.0, 1 - abs(x) / max(1, self.get_width()))
        if alpha <= 0:
            return
        snap.push_opacity(alpha)
        snap.save()
        snap.translate(Graphene.Point().init(x, 0))
        self.snapshot_child(self.child, snap)
        snap.restore()
        snap.pop()
