"""The seek bar and the wave behind it: a line that fills as it plays, with a dot to grab
under the pointer (Seek), and soft hills rising from its played part with the music
(Wave, from wave.py's Cava and hills()).
"""

import colorsys

from gi.repository import Gdk, GLib, Graphene, Gsk, Gtk

from mars_shell.shared.motion import GLIDE, Spring

from .wave import ALPHA, Cava, hills
from .widgets import BEAT

HEIGHT = 34        # px; fixed, whatever the bar is doing
LINE_Y = 25        # px down to the line; above it is the wave's room (WAVE_HEIGHT)
WAVE_HEIGHT = 20   # px the hills may rise above the line
LINE = (4, 7)      # px thick: resting, under the pointer
KNOB = (0, 6.5, 8.5)  # px radius of the dot: resting (none), under the pointer, held


def rgba(spec: str, alpha: float = 1.0) -> Gdk.RGBA:
    color = Gdk.RGBA()
    color.parse(spec)
    color.alpha = alpha
    return color


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def shades(hex_color: str) -> list[Gdk.RGBA]:
    """Three neighbours of a colour, for hills that overlap without merging."""
    r, g, b = (int(hex_color[i:i + 2], 16) / 255 for i in (1, 3, 5))
    h, l, s = colorsys.rgb_to_hls(r, g, b)
    out = []
    for dh, dl in ((0, 0), (-0.04, 0.1), (0.04, -0.06)):
        r, g, b = colorsys.hls_to_rgb((h + dh) % 1, min(max(l + dl, 0), 1), s)
        out.append(Gdk.RGBA(red=r, green=g, blue=b, alpha=ALPHA))
    return out


class Wave(Gtk.Widget):
    """Behind the seek bar: a soft hill per frequency band rising from its line, swelling
    with the music and drifting sideways, fading out toward both ends. Without cava, or
    while paused, the hills settle and the plain line is left."""

    def __init__(self, seek: "Seek"):
        super().__init__(can_target=False)
        self.seek = seek
        self.colors = shades("#ffffff")
        self.cava = Cava()
        self.active = False
        self.moving = False
        self.last = 0

    def set_active(self, playing: bool):
        """cava runs only while the music does; the hills then rise, or sink and stop."""
        if playing == self.active:
            return
        self.active = playing
        self.cava.run(playing)
        if not self.moving:
            self.moving, self.last = True, 0
            BEAT.join(self.step)

    def stop(self):
        """cava off and the hills gone at once (the panel closed)."""
        self.active = False
        self.cava.run(False)
        self.cava.levels = [0.0] * len(self.cava.levels)
        BEAT.leave(self.step)
        self.moving = False

    def step(self, now: int) -> bool:
        dt = min((now - self.last) / 1e6, 0.1) if self.last else 0
        self.last = now
        self.moving = self.cava.step(dt)  # settled flat: stop until it plays again
        self.queue_draw()
        return self.moving

    def do_snapshot(self, snapshot):
        ok, rect = self.seek.compute_bounds(self)
        if not ok or self.cava.flat():
            return
        x0, width = rect.get_x(), rect.get_width()
        span = width * self.seek.fraction()
        # The hills live on what's been played, like One UI's: they ride the filled part
        # of the line and die out at its start and at the playhead. Their width follows
        # the line, not the played part, so early in a song they're few and low rather
        # than squeezed into spikes; and they start small, not as a spike.
        grow = min(1.0, span / (width * 0.3)) if width else 0
        for i, points in hills(x0, span, rect.get_y() + LINE_Y, WAVE_HEIGHT * grow, self.cava.levels,
                               reach=max(span, width * 0.4)):
            path = Gsk.PathBuilder.new()
            path.move_to(*points[0])
            for x, y in points[1:]:
                path.line_to(x, y)
            path.close()
            snapshot.append_fill(path.to_path(), Gsk.FillRule.WINDING, self.colors[i % len(self.colors)])


class Seek(Gtk.Widget):
    """The seek bar: a line that fills as it plays. Under the pointer it thickens and a
    dot grows out of the playhead to grab, as on YouTube; the dot grows more while it's
    held. All of it is drawn, at a fixed size, so nothing around it moves. A drag moves
    only the dot, the times and the lyrics; the player seeks once, on release, so it
    doesn't stutter along. on_scrub(value, done) runs on every move, then once more
    with done=True."""

    def __init__(self, on_scrub):
        super().__init__(hexpand=True, height_request=HEIGHT)
        self.on_scrub = on_scrub
        self.upper, self.value = 1.0, 0.0
        self.hovered = self.held = False
        self.hover = Spring.feel(GLIDE)  # 0..1, toward hovered (or held)
        self.grab = Spring.feel(GLIDE)   # 0..1, toward held
        self.anim, self.last, self.start_x = 0, 0, 0.0
        self.set_color("#ffffff")
        motion = Gtk.EventControllerMotion()
        motion.connect("enter", lambda *_: self.set_hovered(True))
        motion.connect("leave", lambda *_: self.set_hovered(False))
        self.add_controller(motion)
        drag = Gtk.GestureDrag(button=Gdk.BUTTON_PRIMARY)
        drag.connect("drag-begin", self.on_begin)
        drag.connect("drag-update", lambda _g, dx, _dy: self.scrub(self.start_x + dx))
        drag.connect("drag-end", self.on_end)
        self.add_controller(drag)

    def set_color(self, hex_color: str):
        """The played part and the dot: the cover's colour, or the theme's."""
        self.fill, self.knob = rgba(hex_color, 0.9), rgba(hex_color, 1.0)
        self.track = rgba(hex_color, 0.16)
        self.shadow = rgba("#000000", 0.28)
        self.queue_draw()

    def set_range(self, upper: float):
        self.upper = max(upper, 1e-6)
        self.queue_draw()

    def set_value(self, value: float):
        if not self.held:  # the player's position doesn't pull the dot from under the pointer
            self.value = min(max(value, 0.0), self.upper)
            self.queue_draw()

    def get_value(self) -> float:
        return self.value

    def get_upper(self) -> float:
        return self.upper

    def fraction(self) -> float:
        return self.value / self.upper

    # ── the pointer ──

    def set_hovered(self, on: bool):
        self.hovered = on
        self.animate()

    def on_begin(self, gesture, x, _y):
        gesture.set_state(Gtk.EventSequenceState.CLAIMED)
        self.held, self.start_x = True, x
        self.animate()
        self.scrub(x)  # a click jumps there

    def on_end(self, _gesture, dx, _dy):
        if not self.held:
            return
        self.scrub(self.start_x + dx)
        self.held = False
        self.animate()
        self.on_scrub(self.value, True)

    def scrub(self, x: float):
        width = self.get_width()
        if width <= 0 or not self.held:
            return
        self.value = min(max(x / width, 0.0), 1.0) * self.upper
        self.queue_draw()
        self.on_scrub(self.value, False)

    def reset(self):
        """Not hovered, not held, nothing moving (the panel closed under the pointer)."""
        if self.anim:
            self.remove_tick_callback(self.anim)
            self.anim = 0
        self.hovered = self.held = False
        self.hover.jump(0.0)
        self.grab.jump(0.0)

    # ── drawing ──

    def animate(self):
        """Swell and settle on springs, on the frame clock, only while it's changing."""
        self.hover.target = 1.0 if self.hovered or self.held else 0.0
        self.grab.target = 1.0 if self.held else 0.0
        if not self.anim:
            self.last = 0
            self.anim = self.add_tick_callback(self.step)

    def step(self, _widget, clock) -> bool:
        now = clock.get_frame_time()
        dt = min((now - self.last) / 1e6, 0.05) if self.last else 1 / 120
        self.last = now
        moving = self.hover.step(dt) | self.grab.step(dt)
        self.queue_draw()
        if moving:
            return GLib.SOURCE_CONTINUE
        self.anim = 0
        return GLib.SOURCE_REMOVE

    def do_snapshot(self, snapshot):
        width = self.get_width()
        if width <= 0:
            return
        hover, grab = self.hover.value, self.grab.value
        thick = lerp(LINE[0], LINE[1], hover)
        line = Gsk.RoundedRect()
        line.init_from_rect(Graphene.Rect().init(0, LINE_Y - thick / 2, width, thick), thick / 2)
        snapshot.push_rounded_clip(line)
        snapshot.append_color(self.track, line.bounds)
        x = width * self.fraction()
        snapshot.append_color(self.fill, Graphene.Rect().init(0, LINE_Y - thick / 2, x, thick))
        snapshot.pop()
        if not self.is_sensitive():  # the player can't seek: no dot to grab
            return
        r = lerp(lerp(KNOB[0], KNOB[1], hover), KNOB[2], grab)
        if r < 0.5:  # not hovered: no dot
            return
        dot = Gsk.RoundedRect()
        dot.init_from_rect(Graphene.Rect().init(x - r, LINE_Y - r, 2 * r, 2 * r), r)
        snapshot.append_outset_shadow(dot, self.shadow, 0, 1, 0, 4)
        snapshot.push_rounded_clip(dot)
        snapshot.append_color(self.knob, dot.bounds)
        snapshot.pop()
