"""How things move, for every panel: one spring, named feels, and Presence (a widget's
way in and out).

Rules every panel follows, so they all feel like one thing:
  - everything moves on springs, so any motion can be interrupted and picks up from
    where it is, with its speed (tapping a key twice mid-animation doesn't jump)
  - entrances settle with a hair of overshoot; exits don't overshoot and are quicker
  - nothing takes much over 300 ms to read as done
"""

import math
import weakref

from gi.repository import Gdk, GLib, Graphene, Gsk, Gtk

from .spring import (ARRIVE, AURA, DRIFT, ENTER, FADE, GLIDE, FLY, FLY_ACROSS, LEAVE, LEAVE_LIMIT_MS, PAGE, POP, PRESS, SNAP, SYLLABLE,  # noqa: F401
                     STRETCH, TRACK, UNFOLD, VOICE, WOBBLE, Envelope, Spring, stiffness)
from .tokens import BLUR, CARD

PRESS_SCALE = 0.92  # how far a pressed control sinks (press())
TRIP_SHRINK = 0.6   # a Presence flying home ends this much smaller (set_home)


class Ticker:
    """The one frame loop: calls step(dt) on `widget`'s frame clock while it returns True,
    and only then (nothing ticks at rest). Everything that moves on springs runs through
    one of these, so they all see the same dt (capped at 50 ms: a stalled frame doesn't
    fling a spring)."""

    def __init__(self, widget: Gtk.Widget, step):
        self.widget, self.step = widget, step
        self.tick = None
        self.last = None
        self.paused = False  # its widget went off screen mid-motion: on again once it's back
        self.watching = False

    @property
    def running(self) -> bool:
        return self.tick is not None or self.paused

    def run(self) -> None:
        self.paused = False
        if self.tick is None:
            self.last = None
            self.tick = self.widget.add_tick_callback(self.on_tick)
        if not self.watching:  # (through a weak reference: GTK holding it would hold the widget)
            self.watching = True
            me = weakref.ref(self)
            self.widget.connect("unrealize", _ticker_off, me)
            self.widget.connect("realize", _ticker_on, me)

    def stop(self) -> None:
        self.paused = False
        if self.tick is not None:
            self.widget.remove_tick_callback(self.tick)
            self.tick = None

    def pause(self) -> None:
        """Off screen (taken out of its window, or the window gone): no frames come, and a
        tick callback left waiting for them would keep the widget forever. Picked up again
        from where it was if the widget comes back."""
        if self.tick is not None:
            self.widget.remove_tick_callback(self.tick)
            self.tick = None
            self.paused = True

    def on_tick(self, _widget, clock) -> bool:
        now = clock.get_frame_time() / 1e6
        dt = min(0.05, now - self.last) if self.last else 1 / 60
        self.last = now
        tick = self.tick
        if self.step(dt):
            return GLib.SOURCE_CONTINUE
        if self.tick == tick:  # (unless the step's ending already started the next run)
            self.tick = None
        return GLib.SOURCE_REMOVE


def _ticker_off(_widget, me) -> None:
    ticker = me()
    if ticker is not None:
        ticker.pause()


def _ticker_on(_widget, me) -> None:
    ticker = me()
    if ticker is not None and ticker.paused:
        ticker.run()


def springs_step(*springs):
    """A Ticker step for springs that just need stepping: (dt) -> any still moving."""
    def step(dt):
        moving = False
        for spring in springs:
            moving |= spring.step(dt)
        return moving
    return step


class Presence(Gtk.Widget):
    """Shows its one child scaled, lifted and faded around an origin, and animates them on
    springs: enter() brings it in, leave() takes it away. The origin is a fraction of its
    own size: (1, 0) grows out of the top right corner (a panel under its bar icon),
    (0.5, 0.5) out of the middle.

    set_origin_px() pins the origin to a point instead (the emoji picker grows out of the
    text caret). While it animates it draws a picture of the child, rendered once at full
    size as each animation starts, and scales that: the live child would be re-rasterized
    at every new scale (color emoji drop to ~27 fps), and GSK keeps the glyphs it made at
    each of those scales, so the host grew ~4-5 MB every ten opens (flat with the picture,
    measured). cache=False draws the live child, for content that must keep moving while
    it enters (the OSD's bar gliding to its new level).

    The compositor's blur behind its glass (backdrop-filter) is asked for by GTK from what
    it draws, and a picture asks for none: alone, the card would come in sharp-backed and
    its blur pop in as it settled (and vanish the moment it left). So the picture is drawn
    over a stand-in for each .glass in it (stand_ins()), scaled and moved with it, while it
    enters and until it's half faded leaving. The blur itself can't fade (it's whole or
    nothing): the panel's layer has Hyprland's fade (windows.lua) for that.

    set_shift() draws it moved (a card being dragged: nothing is laid out again while it
    follows the pointer). set_home() gives it somewhere to go back to: its next leave
    travels there (a card dragged away flies home into the bar as it closes), shrinking
    into the origin and fading only at the end; an enter during that trip flies it back
    out."""

    __gtype_name__ = "MarsShellPresence"

    def __init__(self, child: Gtk.Widget, origin=(0.5, 0.5), lift: float = 0.0,
                 shrink: float = 0.90, cache: bool = True):
        super().__init__(layout_manager=Gtk.BinLayout())
        child.set_parent(self)
        self.child = child
        self.origin, self.lift_px, self.shrink = origin, lift, shrink
        self.origin_px = None  # (x, y) px, when set_origin_px() pinned it
        self.cache = cache
        self.picture = None    # (texture, rect, scale, stand-ins) while an animation runs, with cache
        self.scale = Spring.feel(ENTER, 1.0)
        self.lift = Spring.feel(ENTER, 0.0)
        self.alpha = Spring.feel(FADE, 1.0)
        self.ticker = Ticker(self, self.on_step)
        self.after_leave = None
        self.leave_limit = None
        self.shift = (0.0, 0.0)  # px it's drawn moved by (set_shift)
        self.home = None         # (dx, dy) px its leave travels (set_home)
        self.trip = Spring.feel(GLIDE, 0.0)  # how far along that trip, 0 to 1
        self.tripping = False    # the trip drives scale and alpha (on_step)

    def do_dispose(self):
        self.stop()
        self.cancel_limit()
        self.after_leave = None
        if self.child is not None:
            self.child.unparent()
            self.child = None

    def set_origin_px(self, x: float, y: float) -> None:
        """Grow out of / shrink into this point (px, in this widget) from now on."""
        self.origin_px = (x, y)

    def set_shift(self, x: float, y: float) -> None:
        """Draw it moved by (x, y) px from where it's laid out."""
        self.shift = (x, y)
        self.queue_draw()

    def set_home(self, home) -> None:
        """(dx, dy) px from where it is to where its next leave should take it, or None
        to leave in place."""
        if not self.tripping:
            self.home = home

    def enter(self) -> None:
        """From small, lifted and clear to in place. Interrupting a leave carries on from
        wherever that had got to, instead of starting over."""
        self.after_leave = None
        self.cancel_limit()
        if self.tripping:  # on its way home: back out the way it came
            self.trip.target = 0.0
            self.run()
            return
        if not self.ticker.running and self.alpha.value >= 1.0:  # was fully shown or never drawn
            self.scale.jump(self.shrink)
            self.lift.jump(self.lift_px)
            self.alpha.jump(0.0)
        for spring, feel in ((self.scale, ENTER), (self.lift, ENTER)):
            spring.set_feel(feel)
        self.scale.target, self.lift.target, self.alpha.target = 1.0, 0.0, 1.0
        self.run()

    def leave(self, then=None) -> None:
        """Shrink back toward the origin and fade; `then` once it's gone."""
        self.after_leave = then
        if self.home is not None:
            self.tripping = True
            self.trip.target = 1.0
            self.run()
            self.cancel_limit()
            self.leave_limit = GLib.timeout_add(LEAVE_LIMIT_MS, self.finish_leave)
            return
        for spring in (self.scale, self.lift):
            spring.set_feel(LEAVE)
        self.scale.target = 1 - (1 - self.shrink) * 0.6
        self.lift.target = self.lift_px * 0.75
        self.alpha.target = 0.0
        self.run()
        self.cancel_limit()
        self.leave_limit = GLib.timeout_add(LEAVE_LIMIT_MS, self.finish_leave)

    def finish_leave(self) -> bool:
        """End a leave now: from the last frame of it, or from the time limit."""
        self.leave_limit = None
        self.stop()
        self.alpha.jump(0.0)
        if self.tripping:  # home: from here it enters like any other time
            self.tripping, self.home = False, None
            self.trip.jump(0.0)
            self.scale.jump(1 - (1 - self.shrink) * 0.6)
            self.lift.jump(self.lift_px * 0.75)
        if self.after_leave:
            then, self.after_leave = self.after_leave, None
            then()
        return GLib.SOURCE_REMOVE

    def cancel_limit(self) -> None:
        if self.leave_limit is not None:
            GLib.source_remove(self.leave_limit)
            self.leave_limit = None

    def settle(self) -> None:
        """Jump to fully shown (for a window shown without its entrance)."""
        self.stop()
        self.scale.jump(1.0)
        self.lift.jump(0.0)
        self.alpha.jump(1.0)
        self.queue_draw()

    def run(self) -> None:
        self.picture = None  # a fresh picture for each animation: the content may have changed
        self.ticker.run()

    def stop(self) -> None:
        self.picture = None
        self.ticker.stop()

    def on_step(self, dt) -> bool:
        if self.tripping:
            return self.trip_step(dt)
        moving = False
        for spring in (self.scale, self.lift, self.alpha):
            moving |= spring.step(dt)
        self.queue_draw()
        leaving = self.alpha.target == 0.0
        if leaving and self.alpha.value < 0.02:  # gone enough: don't wait out the tail
            moving = False
        elif not leaving and moving and self.in_place():
            # arrived to the eye: the springs' numeric tail would keep the (softer) picture
            # up for another ~300 ms, so jump the last sub-pixel and draw the live child
            for spring in (self.scale, self.lift, self.alpha):
                spring.jump(spring.target)
            moving = False
        if moving:
            return True
        self.ticker.tick = None  # it ends with this frame (finish_leave's stop() is then a no-op)
        self.picture = None
        if leaving:
            self.cancel_limit()
            self.finish_leave()
        return False

    def trip_step(self, dt) -> bool:
        """Going home (or back out): the trip carries the scale and the fade with it."""
        moving = self.trip.step(dt)
        p = self.trip.value
        self.scale.jump(1 - TRIP_SHRINK * p)
        self.lift.jump(0.0)
        self.alpha.jump(min(1.0, max(0.0, 1 - p ** 3)))  # it fades only near the end
        self.queue_draw()
        going = self.trip.target > 0
        if (going and p < 0.97) or (not going and moving):
            return True
        self.ticker.tick = None
        self.picture = None
        if going:
            self.cancel_limit()
            self.finish_leave()
        else:  # back out where it was
            self.tripping = False
        return False

    def in_place(self) -> bool:
        """Entering, and what's left of the motion is under half a pixel and slow."""
        size = max(self.get_width(), self.get_height(), 1)
        off = abs(self.scale.value - 1) * size + abs(self.lift.value)
        speed = abs(self.scale.speed) * size + abs(self.lift.speed)  # px/s
        return off < 0.5 and speed < 30 and self.alpha.value > 0.99

    def surface_scale(self) -> float | None:
        native = self.get_native()
        surface = native.get_surface() if native else None
        return surface.get_scale() if surface else None

    def render_picture(self):
        """The child drawn once into a texture at the output's scale -> (texture, rect, scale).
        Its pixels sit on the screen's pixels (at a fractional scale this widget rarely
        starts on a whole device pixel), so near the end it's a copy, not a resampling."""
        f = self.surface_scale()  # device px per logical px (fractional scaling too)
        if f is None:
            return None
        native = self.get_native()
        ok, p = self.compute_point(native, Graphene.Point().init(0, 0))
        sx, sy = native.get_surface_transform()
        dx, dy = ((p.x + sx) * f % 1, (p.y + sy) * f % 1) if ok else (0.0, 0.0)
        shot = Gtk.Snapshot()
        shot.translate(Graphene.Point().init(dx, dy))
        shot.scale(f, f)
        self.snapshot_child(self.child, shot)
        node = shot.to_node()
        if node is None:
            return None
        b = node.get_bounds().round_extents()
        texture = native.get_renderer().render_texture(node, b)
        rect = Graphene.Rect().init((b.origin.x - dx) / f, (b.origin.y - dy) / f,
                                    b.size.width / f, b.size.height / f)
        return texture, rect, f, self.stand_ins()

    def stand_ins(self) -> list:
        """A blur stand-in for each .glass in the child (and not inside another): the
        shape of the blur GTK would ask the compositor for, drawn under the picture so it
        asks for the same. A pill (.glass.pill) is round; any other glass is CARD round."""
        out, todo = [], [self.child]
        while todo:
            widget = todo.pop()
            if not widget.get_mapped():
                continue
            if widget.has_css_class("glass"):
                ok, b = widget.compute_bounds(self)
                if ok:
                    radius = min(b.size.width, b.size.height) / 2 if widget.has_css_class("pill") else CARD
                    clip = Gsk.RoundedRect()
                    clip.init_from_rect(b, radius)
                    out.append((b, clip))
                continue
            child = widget.get_first_child()
            while child is not None:
                todo.append(child)
                child = child.get_next_sibling()
        return out

    def do_snapshot(self, snap) -> None:
        alpha = min(1.0, max(0.0, self.alpha.value))
        if alpha <= 0.0:
            return
        scale, lift = self.scale.value, self.lift.value
        tx, ty = self.shift
        if self.tripping:
            tx += self.home[0] * self.trip.value
            ty += self.home[1] * self.trip.value
        moved = abs(scale - 1) > 1e-4 or abs(lift) > 1e-3 or abs(tx) > 1e-3 or abs(ty) > 1e-3
        if moved:
            if self.origin_px:
                ox, oy = self.origin_px
            else:
                ox = self.get_width() * self.origin[0]
                oy = self.get_height() * self.origin[1]
            snap.save()
            snap.translate(Graphene.Point().init(ox + tx, oy + lift + ty))
            snap.scale(scale, scale)
            snap.translate(Graphene.Point().init(-ox, -oy))
        if alpha < 1:
            snap.push_opacity(alpha)
        if self.picture is not None and self.picture[2] != self.surface_scale():
            # a never-shown window's first frames are drawn at a guessed scale (2 on a 1.6
            # output) until the compositor says; a picture made then would be off-grid
            self.picture = None
        if self.cache and self.ticker.running and self.picture is None:
            # rendered here, where the child is laid out (GDK logs a harmless frame-timing
            # warning for it; rendering from the tick instead met unallocated children and
            # cost ~100 ms on the emoji picker's first frame)
            self.picture = self.render_picture()
        if self.cache and self.ticker.running and self.picture:
            texture, rect, _, stand_ins = self.picture
            entering = self.alpha.target == 1.0 and not self.tripping
            blurred = stand_ins and (entering or alpha >= 0.5)
            if blurred:
                # GTK's own recipe for a backdrop-filter (copy, then blur a paste of it),
                # which is what it reads the compositor's blur off
                snap.push_copy()
                for bounds, clip in stand_ins:
                    snap.push_rounded_clip(clip)
                    snap.push_blur(BLUR)
                    snap.append_paste(bounds, 0)
                    snap.pop()
                    snap.pop()
            snap.append_scaled_texture(texture, Gsk.ScalingFilter.TRILINEAR, rect)
            if blurred:
                snap.pop()
        else:
            self.snapshot_child(self.child, snap)
        if alpha < 1:
            snap.pop()
        if moved:
            snap.restore()


class Nudge(Gtk.Widget):
    """Its one child drawn shifted sideways, scaled and turned about its centre on springs,
    through a snapshot transform, so nothing around it moves. feel: the sideways spring's
    (GLIDE: a dart and back; WOBBLE: a head-shake). The scale moves on GLIDE, or on PRESS
    when press() drives it; the angle on GLIDE (a disclosure chevron turning over)."""

    __gtype_name__ = "MarsShellNudge"

    def __init__(self, child: Gtk.Widget, feel=GLIDE, **kw):
        super().__init__(layout_manager=Gtk.BinLayout(), **kw)
        child.set_parent(self)
        self.child = child
        # shown and hidden with its child: a box gives a shown one its spacing, even empty
        self.set_visible(child.get_visible())
        child.connect("notify::visible", _follow_visible)  # (holding nothing: see press())
        self.lift, self.hovered = 1.0, False  # press(lift=): how much it grows under the pointer
        self.x = Spring.feel(feel, 0.0)
        self.scale = Spring.feel(GLIDE, 1.0)
        self.angle = Spring.feel(GLIDE, 0.0)  # degrees
        self.ticker = Ticker(self, self.on_step)

    def do_dispose(self):
        self.settle()
        if self.child is not None:
            self.child.unparent()
            self.child = None

    def shove(self, speed: float) -> None:
        """Push it sideways at `speed` px/s and let the spring bring it back (on WOBBLE, a
        head-shake: a wrong password)."""
        self.x.speed += speed
        self.ticker.run()

    def dart(self, direction: int, px: float = 6.0) -> None:
        """A quick shove that way and back that peaks at px (on a critically damped feel,
        a kick of speed v peaks at v / (w e))."""
        self.shove(direction * px * math.sqrt(self.x.k) * math.e)

    def pop(self, start: float = 0.72) -> None:
        """Grow back into place from smaller (a glyph that just changed)."""
        self.scale.set_feel(GLIDE)
        self.scale.jump(start)
        self.scale.target = 1.0
        self.ticker.run()

    def set_scale(self, scale: float, animate: bool = True, feel=GLIDE) -> None:
        if not animate:
            self.scale.jump(scale)
            self.queue_draw()
            return
        self.scale.set_feel(feel)
        if scale != self.scale.target or self.ticker.running:
            self.scale.target = scale
            self.ticker.run()

    def set_angle(self, degrees: float, animate: bool = True) -> None:
        """Turn it to `degrees` (180: a chevron pointing the other way)."""
        if not animate:
            self.angle.jump(degrees)
            self.queue_draw()
            return
        if degrees != self.angle.target or self.ticker.running:
            self.angle.target = degrees
            self.ticker.run()

    def settle(self) -> None:
        """Jump to where it's going (a hidden panel has no frames to finish on)."""
        self.ticker.stop()
        self.x.jump(0.0)
        self.scale.jump(self.scale.target)
        self.angle.jump(self.angle.target)

    def on_step(self, dt) -> bool:
        moving = self.x.step(dt) | self.scale.step(dt) | self.angle.step(dt)
        self.queue_draw()
        return moving

    def do_snapshot(self, snap) -> None:
        x, s, a = self.x.value, self.scale.value, self.angle.value
        if abs(x) < 1e-3 and abs(s - 1) < 1e-4 and abs(a) < 1e-2:
            self.snapshot_child(self.child, snap)
            return
        w, h = self.get_width(), self.get_height()
        snap.save()
        snap.translate(Graphene.Point().init(w / 2 + x, h / 2))
        snap.scale(s, s)
        if abs(a) >= 1e-2:
            snap.rotate(a)
        snap.translate(Graphene.Point().init(-w / 2, -h / 2))
        self.snapshot_child(self.child, snap)
        snap.restore()


def _follow_visible(child, _pspec) -> None:
    if child.get_parent() is not None:
        child.get_parent().set_visible(child.get_visible())


def press(button: Gtk.Button, lift: float = 1.0) -> Nudge:
    """Make `button` sink a little under the finger and spring back up (PRESS), all of it
    (its hover fill too). It goes into a Nudge, which this returns: put that where the
    button would go. Use this, never a CSS transform transition.

    lift: how much bigger it grows while the pointer is on it, with a hair of overshoot
    (one of a row of emoji to pick: the one you'd get stands out).

    The handlers find their Nudge from the button rather than holding it: a handler holding
    the widget that owns its controller is a loop through GTK that Python's collector can't
    see, and buttons made for each menu that opens would never be freed."""
    nudge = Nudge(button, halign=button.get_halign(), valign=button.get_valign())
    nudge.lift = lift
    click = Gtk.GestureClick(propagation_phase=Gtk.PropagationPhase.CAPTURE)  # watches, never claims
    click.connect("pressed", lambda g, *_: _pressed(g, PRESS_SCALE))
    for signal in ("released", "stopped", "cancel"):
        click.connect(signal, lambda g, *_: _pressed(g, 1.0))
    button.add_controller(click)
    if lift != 1.0:
        pointer = Gtk.EventControllerMotion()
        pointer.connect("enter", lambda c, *_: _hovered(c, True))
        pointer.connect("leave", lambda c, *_: _hovered(c, False))
        button.add_controller(pointer)
    return nudge


def _pressed(controller, scale: float) -> None:
    nudge = controller.get_widget().get_parent()
    if isinstance(nudge, Nudge):
        nudge.set_scale((nudge.lift if nudge.hovered else 1.0) * scale, feel=PRESS)


def _hovered(controller, on: bool) -> None:
    nudge = controller.get_widget().get_parent()
    if isinstance(nudge, Nudge):
        nudge.hovered = on
        nudge.set_scale(nudge.lift if on else 1.0, feel=SNAP if on else GLIDE)


def pop_in(row: Gtk.Widget, start: float = 0.4, gap_ms: int = 16) -> None:
    """Each press()ed control in `row` grows into place in turn (SNAP), from `start`: a row
    of choices opening (the reactions over a message, as its menu opens)."""
    child, turn = row.get_first_child(), 0
    while child is not None:
        if isinstance(child, Nudge):
            child.set_scale(start, animate=False)
            GLib.timeout_add(turn * gap_ms, _grow, child)
            turn += 1
        child = child.get_next_sibling()


def _grow(nudge: "Nudge") -> bool:
    # (gone already, its menu put away: just as it is, no frames asked for)
    nudge.set_scale(nudge.lift if nudge.hovered else 1.0, animate=nudge.get_mapped(), feel=SNAP)
    return False


class Unfold(Gtk.Popover):
    """A popover (a menu) opening out of the point it points to: growing on UNFOLD from FROM,
    a few px nearer that point, and fading in on FADE. leave() takes it away fading and a little smaller (a choice was
    made); put away any other way (Escape, a click elsewhere) it goes at once, GTK taking it
    down before it could be drawn going. While it leaves it still holds the keyboard and
    the pointer (a popover's grab): a key pressed then, or another popover asked for
    (Unfold.finish_going()), ends it at once."""

    __gtype_name__ = "MarsShellUnfold"
    FROM = 0.90  # how small it opens from
    TO = 0.96    # how small it fades out to
    DROP = 4.0   # px it comes from toward where it was asked for (and goes back), as it fades
    going = None  # the one leaving now, if one is

    @classmethod
    def finish_going(cls) -> None:
        """Take the one leaving away now: a popover opening while it's there wouldn't
        show (GDK maps a grabbing popup only over the topmost one)."""
        if cls.going is not None:
            cls.going.left()

    def __init__(self, **kw):
        super().__init__(**kw)
        self.scale = Spring.feel(UNFOLD, self.FROM)
        self.alpha = Spring.feel(FADE, 0.0)
        self.scale.target = self.alpha.target = 1.0
        self.leaving = 0  # the timeout that ends leave() with no frames coming
        self.ticker = Ticker(self, self.on_step)
        self.connect("map", Unfold._mapped)    # (functions, not closures over it: they'd
        self.connect("closed", Unfold._closed)  # hold it through GTK, past Python's sight)
        keys = Gtk.EventControllerKey(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", Unfold._key)
        self.add_controller(keys)

    @staticmethod
    def _mapped(pop) -> None:
        pop.ticker.run()

    @staticmethod
    def _closed(pop) -> None:
        pop.ticker.stop()
        if pop.leaving:
            GLib.source_remove(pop.leaving)
            pop.leaving = 0
        if Unfold.going is pop:
            Unfold.going = None

    @staticmethod
    def _key(controller, keyval, *_) -> bool:
        pop = controller.get_widget()
        if not pop.leaving:
            return False
        # a choice was made: nothing in it answers keys any more. What's typed goes on to
        # what has the focus under it (Reply, then typing at once); Enter, Escape and space
        # don't (Enter held down after a choice would send).
        parent = pop.get_parent()
        pop.left()
        focus = parent.get_root().get_focus() if parent is not None and parent.get_root() else None
        if focus is not None and keyval not in (Gdk.KEY_Return, Gdk.KEY_KP_Enter, Gdk.KEY_Escape, Gdk.KEY_space):
            controller.forward(focus)
        return True

    def leave(self) -> None:
        if self.leaving:
            return
        if not self.get_mapped():
            self.popdown()
            return
        Unfold.finish_going()
        Unfold.going = self
        self.set_can_target(False)
        self.scale.set_feel(LEAVE)
        self.scale.target, self.alpha.target = self.TO, 0.0
        self.leaving = GLib.timeout_add(LEAVE_LIMIT_MS, self.left)
        self.ticker.run()

    def left(self) -> bool:
        """Gone, now (the end of leave())."""
        if self.leaving:
            GLib.source_remove(self.leaving)  # (fine from inside it: it isn't run again)
            self.leaving = 0
        if Unfold.going is self:
            Unfold.going = None
        self.popdown()
        return False

    def on_step(self, dt) -> bool:
        moving = self.scale.step(dt)
        moving = self.alpha.step(dt) or moving
        self.queue_draw()
        if self.leaving and (not moving or self.alpha.value < 0.02):
            self.left()
            return False
        return moving

    def origin(self) -> tuple[float, float]:
        """The point it points to, in its own space (inside it): where it opens out of."""
        w, h = self.get_width(), self.get_height()
        x, y = w / 2, 0.0
        parent, surface = self.get_parent(), self.get_surface()
        native = parent.get_native() if parent is not None else None
        has, at = self.get_pointing_to()
        if has and native is not None and isinstance(surface, Gdk.Popup):
            ok, p = parent.compute_point(native, Graphene.Point().init(at.x + at.width / 2, at.y + at.height / 2))
            if ok:
                nx, ny = native.get_surface_transform()
                sx, sy = self.get_surface_transform()
                x = p.x + nx - surface.get_position_x() - sx
                y = p.y + ny - surface.get_position_y() - sy
        return max(0.0, min(w, x)), max(0.0, min(h, y))

    def do_snapshot(self, snap) -> None:
        if not self.ticker.running:
            Gtk.Popover.do_snapshot(self, snap)
            return
        x, y = self.origin()
        s = self.scale.value
        alpha = max(0.0, min(1.0, self.alpha.value))
        toward = -1 if y < self.get_height() / 2 else 1  # (opening down from it, or up)
        snap.push_opacity(alpha)
        snap.save()
        snap.translate(Graphene.Point().init(x, y + toward * self.DROP * (1 - alpha)))
        snap.scale(s, s)
        snap.translate(Graphene.Point().init(-x, -y))
        Gtk.Popover.do_snapshot(self, snap)
        snap.restore()
        snap.pop()


class Glide:
    """Scrolls a ScrolledWindow to a spot on the GLIDE spring, from wherever it is and with
    the speed it has (a glide in flight turns toward the new spot, it doesn't restart).
    The one way a list scrolls something into view."""

    def __init__(self, scroller: Gtk.ScrolledWindow):
        self.scroller = scroller
        self.spring = Spring.feel(GLIDE)
        self.ticker = Ticker(scroller, self.on_step)

    @property
    def running(self) -> bool:
        return self.ticker.running

    def to(self, y: float, animate: bool = True) -> None:
        adj = self.scroller.get_vadjustment()
        y = max(adj.get_lower(), min(y, adj.get_upper() - adj.get_page_size()))
        if not animate or self.scroller.get_frame_clock() is None:
            self.stop()
            adj.set_value(y)
            return
        if not self.ticker.running:  # from where it is (it may have been scrolled by hand)
            self.spring.jump(adj.get_value())
        self.spring.target = y
        self.ticker.run()

    def into_view(self, top: float, bottom: float, animate: bool = True) -> None:
        """Scroll just enough that top..bottom (px, in the scrolled content) shows."""
        adj = self.scroller.get_vadjustment()
        view = self.spring.target if self.ticker.running else adj.get_value()
        if top < view:
            self.to(top, animate)
        elif bottom > view + adj.get_page_size():
            self.to(bottom - adj.get_page_size(), animate)

    def stop(self) -> None:
        self.ticker.stop()

    def on_step(self, dt) -> bool:
        moving = self.spring.step(dt)
        self.scroller.get_vadjustment().set_value(self.spring.value)
        return moving


class Grow(Gtk.Widget):
    """Its one child at the height the child wants, reached on the GLIDE spring: a list
    whose rows come and go (the launcher's results) grows and shrinks instead of jumping.
    While it's shorter than the child, the child is cut off at its bottom edge. Before
    it's on screen it takes the height at once (a panel opening doesn't grow into place).
    set_open(False) folds it away to nothing (the hotspot page's settings, the hotspot off):
    the child stays drawn as it's cut away, and takes no clicks or focus while closed."""

    __gtype_name__ = "MarsShellGrow"

    def __init__(self, child: Gtk.Widget, **kw):
        super().__init__(overflow=Gtk.Overflow.HIDDEN, **kw)
        child.set_parent(self)
        self.child = child
        self.height = Spring.feel(GLIDE, 0.0)
        self.ticker = Ticker(self, self.on_step)
        self.open = True

    def set_open(self, open_: bool) -> None:
        if open_ == self.open:
            return
        self.open = open_
        self.child.set_can_focus(open_)
        self.child.set_can_target(open_)
        self.queue_resize()

    def do_dispose(self):
        self.ticker.stop()
        if self.child is not None:
            self.child.unparent()
            self.child = None

    def settle(self) -> None:
        """Jump to the child's height (it's being hidden, or shouldn't animate this time)."""
        self.ticker.stop()
        self.height.jump(self.height.target)
        self.queue_resize()

    def on_step(self, dt) -> bool:
        moving = self.height.step(dt)
        self.queue_resize()
        return moving

    def do_get_request_mode(self):
        return Gtk.SizeRequestMode.HEIGHT_FOR_WIDTH

    def do_measure(self, orientation, for_size):
        if orientation == Gtk.Orientation.HORIZONTAL:
            # the width it wants at any height: its own height is the spring's, often less
            # than the child needs, and the child warns when measured for a height that small
            low, natural, _, _ = self.child.measure(orientation, -1)
            return low, natural, -1, -1
        low, natural, _, _ = self.child.measure(orientation, for_size)
        if not self.open:
            natural = 0
        if for_size < 0:  # no width yet: wrapped text would be measured at its narrowest
            h = max(0, round(self.height.value))
            return h, h, -1, -1
        if natural != self.height.target:
            if self.get_mapped():
                self.height.target = natural
                self.ticker.run()
            else:
                self.height.jump(natural)
        h = max(0, round(self.height.value))
        return h, h, -1, -1

    def do_size_allocate(self, width, height, baseline):
        natural = self.child.measure(Gtk.Orientation.VERTICAL, width)[1]
        self.child.allocate(width, max(height, natural), -1, None)

    def do_snapshot(self, snap) -> None:
        self.snapshot_child(self.child, snap)


class Rise(Gtk.Widget):
    """Its one child drifting up `distance` px on the DRIFT spring, fading over the last of
    the way, drawn moved (nothing around it is laid out again): a reaction floating up over
    a call. It starts once it's on screen; then(self) once it's at the top, gone from sight
    (take it out there)."""

    __gtype_name__ = "MarsShellRise"
    FADES_FROM = 0.6  # of the way up: from here it fades out

    def __init__(self, child: Gtk.Widget, distance: float = 120.0, then=None, **kw):
        super().__init__(layout_manager=Gtk.BinLayout(), can_target=False, **kw)
        child.set_parent(self)
        self.child = child
        self.distance, self.then = distance, then
        self.lift = Spring.feel(DRIFT, 0.0)
        self.lift.target = distance
        self.ticker = Ticker(self, self.on_step)
        self.connect("map", lambda w: w.ticker.run())  # (holding nothing: see press())

    def do_dispose(self):
        self.ticker.stop()
        if self.child is not None:
            self.child.unparent()
            self.child = None

    def on_step(self, dt) -> bool:
        self.lift.step(dt)
        self.queue_draw()
        if self.lift.value < self.distance - 0.5:
            return True
        then, self.then = self.then, None
        if then is not None:
            then(self)
        return False

    def do_snapshot(self, snap) -> None:
        way = min(1.0, self.lift.value / self.distance)
        alpha = 1.0 if way < self.FADES_FROM else max(0.0, (1 - way) / (1 - self.FADES_FROM))
        snap.push_opacity(alpha)
        snap.save()
        snap.translate(Graphene.Point().init(0, -self.lift.value))
        self.snapshot_child(self.child, snap)
        snap.restore()
        snap.pop()


class Arrive(Gtk.Widget):
    """Its one child, arriving in a list while it's looked at (a message that just came):
    the room for it opens on the ARRIVE spring, and the child grows out of a bottom corner of
    `anchor` (a bubble's tail: the start side for theirs, the end side, `end`, for yours) as
    it does, filling just the room there is, so what's above moves up with it instead of
    jumping. Or it comes flying (Flights.send): the room opens the same way, and the child
    shows itself where its picture lands. Once it has arrived it's just the child (a later
    change of its height is not animated)."""

    __gtype_name__ = "MarsShellArrive"

    def __init__(self, child: Gtk.Widget, anchor: Gtk.Widget | None = None, end: bool = False, **kw):
        # (drawn whole as it grows: the list's edge, not its own, cuts what's still below)
        # (and out of the pointer's way till it's in place: drawn moved, it isn't where it's laid out)
        super().__init__(overflow=Gtk.Overflow.VISIBLE, can_target=False, **kw)
        child.set_parent(self)
        self.child, self.anchor, self.end = child, anchor or child, end
        self.height = Spring.feel(ARRIVE, 0.0)
        self.ticker = Ticker(self, self.on_step)
        self.started = False
        self.arrived = False
        self.flying = False  # its picture is on its way here (Flights): not drawn here till it lands
        self.flew = False    # it came that way: whole once landed, not grown out of a corner

    def do_dispose(self):
        self.ticker.stop()
        if self.child is not None:
            self.child.unparent()
            self.child = None

    def replace(self, child: Gtk.Widget, anchor: Gtk.Widget | None = None) -> None:
        """Another child in its place (the same message, changed), arriving or not."""
        self.child.unparent()
        child.set_parent(self)
        self.child, self.anchor = child, anchor or child
        self.queue_resize()

    def picture(self):
        """The child as drawn here (a render node, in this widget's space): what flies."""
        shot = Gtk.Snapshot()
        self.snapshot_child(self.child, shot)
        return shot.to_node()

    def land(self) -> None:
        self.flying, self.flew = False, True
        self.set_can_target(self.arrived)
        self.queue_draw()

    def on_step(self, dt) -> bool:
        moving = self.height.step(dt)
        if not moving:
            self.arrived = True
            self.set_can_target(not self.flying)
        self.queue_resize()
        return moving

    def do_get_request_mode(self):
        return Gtk.SizeRequestMode.HEIGHT_FOR_WIDTH

    def do_measure(self, orientation, for_size):
        if orientation == Gtk.Orientation.HORIZONTAL:
            return self.child.measure(orientation, -1 if not self.arrived else for_size)
        low, natural, _, _ = self.child.measure(orientation, for_size)
        if self.arrived:
            return low, natural, -1, -1
        if for_size < 0:  # (no width yet: wrapped words would be measured at their narrowest)
            h = max(0, round(self.height.value))
            return h, h, -1, -1
        if not self.started or natural != self.height.target:
            if not self.started and self.flying:
                self.height.set_feel(FLY)  # (the room opens as the picture comes up to it)
            self.started = True
            self.height.target = natural
            self.ticker.run()
        h = max(0, round(self.height.value))
        return h, h, -1, -1

    def do_size_allocate(self, width, height, baseline):
        natural = self.child.measure(Gtk.Orientation.VERTICAL, width)[1]
        if self.arrived:
            self.child.allocate(width, max(height, natural), -1, None)
            return
        # its own height, its bottom on the room's: it grows out of the room's bottom
        self.child.allocate(width, natural, -1, Gsk.Transform().translate(Graphene.Point().init(0, height - natural)))

    def do_snapshot(self, snap) -> None:
        if (self.arrived or self.flew) and not self.flying:
            self.snapshot_child(self.child, snap)
            return
        if self.flying or self.height.target <= 0:
            return
        # as big as the room that's open, out of the anchor's bottom corner
        share = max(0.0, self.height.value / self.height.target)
        ok, b = self.anchor.compute_bounds(self)
        x = (b.origin.x + b.size.width if self.end else b.origin.x) if ok else 0.0
        y = self.get_height()
        snap.push_opacity(min(1.0, share * 2))
        snap.save()
        snap.translate(Graphene.Point().init(x, y))
        snap.scale(max(0.01, share), max(0.01, share))
        snap.translate(Graphene.Point().init(-x, -y))
        self.snapshot_child(self.child, snap)
        snap.restore()
        snap.pop()


class Flights:
    """Pictures flying over `layer`, which draws them over everything in it (its do_snapshot
    calls draw() after its children): a sent message, from the field to its place in the
    list, up on FLY and across a little behind (FLY_ACROSS), so its way bends. Each is an
    Arrive's child; it shows itself there once its picture lands on it."""

    def __init__(self, layer: Gtk.Widget):
        self.layer = layer
        self.flying = []  # [arrive, where from (Graphene.Rect, in layer), up, across]
        self.ticker = Ticker(layer, self.on_step)

    def send(self, arrive: Arrive, start: Graphene.Rect) -> None:
        """arrive's child flies from `start`: its anchor's start edge on start's, centred on
        it top to bottom (the field it was written in)."""
        up, across = Spring.feel(FLY, 0.0), Spring.feel(FLY_ACROSS, 0.0)
        up.target = across.target = 1.0
        arrive.flying = True
        self.flying.append([arrive, start, up, across])
        self.ticker.run()

    def clear(self) -> None:
        """Every one landed at once (what they were flying over is going)."""
        for arrive, *_ in self.flying:
            arrive.land()
        self.flying.clear()

    def on_step(self, dt) -> bool:
        for flight in list(self.flying):
            arrive, _start, up, across = flight
            moving = up.step(dt)
            moving = across.step(dt) or moving
            # (in place to the eye: what's left is under a few tenths of a pixel, and slow)
            close = all(abs(1 - s.value) < 0.002 and abs(s.speed) < 0.02 for s in (up, across))
            if not moving or close or not arrive.get_mapped():
                self.flying.remove(flight)
                arrive.land()
        self.layer.queue_draw()
        return bool(self.flying)

    def draw(self, snap) -> None:
        for arrive, start, up, across in self.flying:
            ok, end = arrive.anchor.compute_bounds(self.layer)
            ok_at, at = arrive.compute_point(self.layer, Graphene.Point().init(0, 0))
            node = arrive.picture() if ok and ok_at else None
            if node is None:
                continue
            w, h = end.size.width, end.size.height
            from_y = start.origin.y + (start.size.height - h) / 2
            x = start.origin.x + (end.origin.x - start.origin.x) * across.value
            y = from_y + (end.origin.y - from_y) * up.value
            snap.save()
            snap.translate(Graphene.Point().init(x, y))
            snap.push_clip(Graphene.Rect().init(0, 0, w, h))  # (the anchor alone: not what's beside it)
            snap.translate(Graphene.Point().init(at.x - end.origin.x, at.y - end.origin.y))
            snap.append_node(node)
            snap.pop()
            snap.restore()
