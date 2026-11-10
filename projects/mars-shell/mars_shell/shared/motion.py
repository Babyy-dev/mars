"""How things move, for every panel: one spring, named feels, and Presence (a widget's
way in and out).

Rules every panel follows, so they all feel like one thing:
  - everything moves on springs, so any motion can be interrupted and picks up from
    where it is, with its speed (tapping a key twice mid-animation doesn't jump)
  - entrances settle with a hair of overshoot; exits don't overshoot and are quicker
  - nothing takes much over 300 ms to read as done
"""

import math

from gi.repository import GLib, Graphene, Gsk, Gtk


class Spring:
    """A value pulled toward `target`: unit mass, stiffness k, damping c."""

    def __init__(self, k: float, c: float, value: float = 0.0):
        self.k, self.c = k, c
        self.value = self.target = value
        self.speed = 0.0

    @classmethod
    def feel(cls, feel: tuple[float, float], value: float = 0.0) -> "Spring":
        return cls(*stiffness(*feel), value=value)

    def set_feel(self, feel: tuple[float, float]) -> None:
        self.k, self.c = stiffness(*feel)

    def jump(self, value: float) -> None:
        self.value = self.target = value
        self.speed = 0.0

    def step(self, dt: float) -> bool:
        """Advance dt seconds; False once it has settled on its target."""
        n = max(1, int(dt / 0.004))  # small steps keep a stiff spring stable
        h = dt / n
        for _ in range(n):
            self.speed += (self.k * (self.target - self.value) - self.c * self.speed) * h
            self.value += self.speed * h
        if abs(self.target - self.value) < 1e-3 and abs(self.speed) < 1e-2:
            self.value, self.speed = self.target, 0.0
            return False
        return True


def stiffness(response: float, damping: float) -> tuple[float, float]:
    """Apple's way to describe a spring -> (k, c). response: seconds for one undamped
    swing; damping: 1 settles without overshoot, lower overshoots more."""
    w = 2 * math.pi / response
    return w * w, 2 * damping * w


# Feels, as (response s, damping). Pick by what the motion means, not by taste per panel.
ENTER = (0.34, 0.78)   # a panel arriving: settles with a little overshoot
LEAVE = (0.20, 1.0)    # a panel going: quick, no overshoot
FADE = (0.16, 1.0)     # opacity: quicker than the scale it goes with
LEAVE_LIMIT_MS = 450   # leave() finishes by then even with no frames coming (output off,
                       # screen locked: the compositor stops asking hidden surfaces to draw)
GLIDE = (0.30, 1.0)    # a value moving (a bar, a number): no overshoot
SNAP = (0.25, 0.55)    # a toggle's mark (a slash, a shackle): fast, ~15% overshoot
POP = (0.24, 0.30)     # an icon reacting to a toggle: springy
WOBBLE = (0.21, 0.20)  # a little head-shake: a few quick, dying swings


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

    The compositor's blur behind a backdrop-filter isn't drawn by GTK, so this can't fade
    it: the panel's layer has Hyprland's fade (windows.lua) for that."""

    __gtype_name__ = "MarsShellPresence"

    def __init__(self, child: Gtk.Widget, origin=(0.5, 0.5), lift: float = 0.0,
                 shrink: float = 0.90, cache: bool = True):
        super().__init__(layout_manager=Gtk.BinLayout())
        child.set_parent(self)
        self.child = child
        self.origin, self.lift_px, self.shrink = origin, lift, shrink
        self.origin_px = None  # (x, y) px, when set_origin_px() pinned it
        self.cache = cache
        self.picture = None    # (texture, rect) while an animation runs, with cache
        self.scale = Spring.feel(ENTER, 1.0)
        self.lift = Spring.feel(ENTER, 0.0)
        self.alpha = Spring.feel(FADE, 1.0)
        self.tick = None
        self.last = None
        self.after_leave = None
        self.leave_limit = None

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

    def enter(self) -> None:
        """From small, lifted and clear to in place. Interrupting a leave carries on from
        wherever that had got to, instead of starting over."""
        self.after_leave = None
        self.cancel_limit()
        if self.tick is None and self.alpha.value >= 1.0:  # was fully shown or never drawn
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
        if self.tick is None:
            self.last = None
            self.tick = self.add_tick_callback(self.on_tick)

    def stop(self) -> None:
        self.picture = None
        if self.tick is not None:
            self.remove_tick_callback(self.tick)
            self.tick = None

    def on_tick(self, _widget, clock) -> bool:
        now = clock.get_frame_time() / 1e6
        dt = min(0.05, now - self.last) if self.last else 1 / 60
        self.last = now
        moving = False
        for spring in (self.scale, self.lift, self.alpha):
            moving |= spring.step(dt)
        self.queue_draw()
        leaving = self.alpha.target == 0.0
        if leaving and self.alpha.value < 0.02:  # gone enough: don't wait out the tail
            moving = False
        if moving:
            return GLib.SOURCE_CONTINUE
        self.tick = None
        self.picture = None
        if leaving:
            self.cancel_limit()
            self.finish_leave()
        return GLib.SOURCE_REMOVE

    def render_picture(self):
        """The child drawn once into a texture at the output's scale -> (texture, rect)."""
        native = self.get_native()
        surface = native.get_surface() if native else None
        if surface is None:
            return None
        f = surface.get_scale()  # device px per logical px (fractional scaling too)
        shot = Gtk.Snapshot()
        shot.scale(f, f)
        self.snapshot_child(self.child, shot)
        node = shot.to_node()
        if node is None:
            return None
        b = node.get_bounds()
        texture = native.get_renderer().render_texture(node, b)
        rect = Graphene.Rect().init(b.origin.x / f, b.origin.y / f, b.size.width / f, b.size.height / f)
        return texture, rect

    def do_snapshot(self, snap) -> None:
        alpha = min(1.0, max(0.0, self.alpha.value))
        if alpha <= 0.0:
            return
        scale, lift = self.scale.value, self.lift.value
        moved = abs(scale - 1) > 1e-4 or abs(lift) > 1e-3
        if moved:
            if self.origin_px:
                ox, oy = self.origin_px
            else:
                ox = self.get_width() * self.origin[0]
                oy = self.get_height() * self.origin[1]
            snap.save()
            snap.translate(Graphene.Point().init(ox, oy + lift))
            snap.scale(scale, scale)
            snap.translate(Graphene.Point().init(-ox, -oy))
        if alpha < 1:
            snap.push_opacity(alpha)
        if self.cache and self.tick is not None and self.picture is None:
            # rendered here, where the child is laid out (GDK logs a harmless frame-timing
            # warning for it; rendering from the tick instead met unallocated children and
            # cost ~100 ms on the emoji picker's first frame)
            self.picture = self.render_picture()
        if self.cache and self.tick is not None and self.picture:
            snap.append_scaled_texture(self.picture[0], Gsk.ScalingFilter.TRILINEAR, self.picture[1])
        else:
            self.snapshot_child(self.child, snap)
        if alpha < 1:
            snap.pop()
        if moved:
            snap.restore()
