"""Elastic edges for a scroller, in place of GTK's overshoot (theme.py hides that: a dark
band and a glow at the end of a list).

    page.append(elastic(Gtk.ScrolledWindow(...)))
    stack.add_named(elastic(scroller, around=overlay), "list")  # with what floats over it

- a touchpad pull past the top or bottom stretches the list with growing resistance
  (the rubber band: it never goes further than the scroller is tall) and lets it spring
  back when the fingers lift
- a fling that runs into an edge bounces off it, as far as it was going fast
- a mouse wheel just stops at the edge, as before

The scroller is drawn shifted (a snapshot transform), so nothing is laid out again while
it moves, and it's clipped to where it sits. It shows and hides with the scroller. It costs nothing until an edge is hit: the
frame callback runs only while the spring is moving.
"""

import math
import time

from gi.repository import Gdk, GLib, Graphene, Gtk

from .spring import GLIDE, Spring

RESIST = 0.55         # the rubber band: d * (1 - 1 / (x * RESIST / d + 1)) for a pull x, height d
BOUNCE_MAX = 0.06     # a fling's bounce goes at most this share of the height
FLING_FOR = 2.0       # s after the fingers lift in which reaching an edge counts as hitting it
LET_GO_MS = 200       # a pull with no events for this long lets go (if no scroll-end comes)


class Elastic(Gtk.Widget):
    """The parent of the scroller (or of `around`, a widget holding it and what floats over
    it, such as a sticky header): draws that shifted by `spring.value` (+: pulled down)."""

    __gtype_name__ = "MarsElastic"

    def __init__(self, scroller: Gtk.ScrolledWindow, around: Gtk.Widget | None = None):
        super().__init__(layout_manager=Gtk.BinLayout())
        self.child = around or scroller
        self.child.set_parent(self)
        self.scroller = scroller
        # a hidden scroller hides this too, so a box doesn't keep spacing for it
        self.set_visible(scroller.get_visible())
        scroller.connect("notify::visible", lambda w, _p: self.set_visible(w.get_visible()))
        self.spring = Spring.feel(GLIDE)
        self.pull = 0.0        # finger travel past the edge (signed like the offset)
        self.held = False      # being pulled now
        self.tick = None
        self.last = None
        self.let_go_timer = 0
        self.fling_until = 0.0
        self.seen = None       # (value, time) of the scroller's last position, for its speed
        scroll = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL,
                                           propagation_phase=Gtk.PropagationPhase.CAPTURE)
        scroll.connect("scroll", self.on_scroll)
        scroll.connect("scroll-end", lambda _c: self.let_go())
        scroll.connect("decelerate", self.on_fling)
        scroller.add_controller(scroll)
        scroller.get_vadjustment().connect("value-changed", self.on_moved)
        self.connect("unmap", lambda _w: self.settle())

    def do_dispose(self):
        self.settle()
        if self.child is not None:
            self.child.unparent()
            self.child = None

    # ── the rubber band ──

    def stretch(self, pull: float) -> float:
        d = max(1, self.get_height())
        return math.copysign(d * (1 - 1 / (abs(pull) * RESIST / d + 1)), pull)

    def unstretch(self, offset: float) -> float:
        d = max(1, self.get_height())
        share = min(abs(offset) / d, 0.95)
        return math.copysign((1 / (1 - share) - 1) * d / RESIST, offset)

    # ── input ──

    def on_scroll(self, ctrl, _dx: float, dy: float) -> bool:
        if ctrl.get_unit() != Gdk.ScrollUnit.SURFACE:
            return False  # a wheel: steps, nothing to stretch
        self.fling_until = 0.0
        if not self.pull:
            adj = self.scroller.get_vadjustment()
            v, top = adj.get_value(), adj.get_lower()
            bottom = max(top, adj.get_upper() - adj.get_page_size())
            if not ((dy < 0 and v <= top + 0.5) or (dy > 0 and v >= bottom - 0.5)):
                return False
            self.pull = self.unstretch(self.spring.value)  # catches a spring-back in flight
        before = self.pull
        self.pull -= dy
        if before and (self.pull > 0) != (before > 0):
            self.pull = 0.0  # pushed back past the edge: from here it scrolls again
        self.held = True
        self.stop()
        self.spring.jump(self.stretch(self.pull))
        self.queue_draw()
        if self.let_go_timer:
            GLib.source_remove(self.let_go_timer)
        self.let_go_timer = GLib.timeout_add(LET_GO_MS, self.let_go)
        return True

    def let_go(self) -> bool:
        if self.let_go_timer:
            GLib.source_remove(self.let_go_timer)
            self.let_go_timer = 0
        if self.held:
            self.held, self.pull = False, 0.0
            self.spring.target = 0.0
            self.run()
        return GLib.SOURCE_REMOVE

    def on_fling(self, _ctrl, _vx: float, _vy: float):
        self.fling_until = time.monotonic() + FLING_FOR

    def on_moved(self, adj: Gtk.Adjustment):
        now, v = time.monotonic(), adj.get_value()
        seen, self.seen = self.seen, (v, now)
        if self.held or now > self.fling_until or not seen or not 0 < now - seen[1] < 0.1:
            return
        top = adj.get_lower()
        bottom = max(top, adj.get_upper() - adj.get_page_size())
        if top < v < bottom:
            return
        # it ran into the edge: carry its speed on into the bounce. A critically damped
        # spring kicked at speed s goes s / (w e) before it turns, so cap s for BOUNCE_MAX.
        self.fling_until = 0.0
        speed = (v - seen[0]) / (now - seen[1])
        cap = BOUNCE_MAX * self.get_height() * math.sqrt(self.spring.k) * math.e
        self.spring.speed = -max(-cap, min(cap, speed))
        self.spring.target = 0.0
        self.run()

    # ── motion ──

    def run(self):
        if self.tick is None:
            self.last = None
            self.tick = self.add_tick_callback(self.on_tick)

    def stop(self):
        if self.tick is not None:
            self.remove_tick_callback(self.tick)
            self.tick = None

    def settle(self):
        """Back in place at once (it's going away, or being taken over)."""
        self.stop()
        if self.let_go_timer:
            GLib.source_remove(self.let_go_timer)
            self.let_go_timer = 0
        self.held, self.pull = False, 0.0
        self.spring.jump(0.0)

    def on_tick(self, _widget, clock) -> bool:
        now = clock.get_frame_time() / 1e6
        dt = min(0.05, now - self.last) if self.last else 1 / 60
        self.last = now
        moving = self.spring.step(dt)
        self.queue_draw()
        if moving:
            return GLib.SOURCE_CONTINUE
        self.tick = None
        return GLib.SOURCE_REMOVE

    def do_snapshot(self, snap):
        offset = self.spring.value
        if abs(offset) < 0.01:
            self.snapshot_child(self.child, snap)
            return
        w, h = self.get_width(), self.get_height()
        # clipped top and bottom only: a scroller may reach out sideways (a scrollbar gutter)
        snap.push_clip(Graphene.Rect().init(-w, 0, 3 * w, h))
        snap.save()
        snap.translate(Graphene.Point().init(0, offset))
        self.snapshot_child(self.child, snap)
        snap.restore()
        snap.pop()


def elastic(scroller: Gtk.ScrolledWindow, around: Gtk.Widget | None = None) -> Elastic:
    """Wrap a scroller, or `around` (which holds it): put what this returns where that would go."""
    return Elastic(scroller, around)
