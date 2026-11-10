"""The panel's moving parts: the shared Beat they step on, the flowing Backdrop, the
Marquee title, FadeEdges for the lyrics, and Moving (a child shifted and scaled on
springs: the skip arrows' dart, the play glyph's pop, the cover settling when paused).
"""

import math
import time

from gi.repository import Gdk, GLib, Graphene, Gsk, Gtk

from mars_shell.shared.motion import GLIDE, Spring

# The backdrop's copies of the cover (see Backdrop): size against the card's longer
# side, spin in degrees/s, how far its centre wanders, phase. The first covers the
# whole card even turned; the rest swirl over it.
BACKDROP_LAYERS = ((1.6, 2.5, 0.05, 0.0), (0.95, -4.0, 0.22, 2.1), (0.65, 6.0, 0.3, 4.2), (0.4, -8.0, 0.35, 5.5))
BACKDROP_LIVE_BLUR = 30  # px: the moving copies are blurred together on the GPU, as Apple
                         # does, so they melt into one another. Only on frames that are
                         # drawn: while it flows, ANIMATION_FPS; paused, none.
BACKDROP_FADE = 1.2  # s for a new cover to blend in
BACKDROP_EASE = 0.8  # s for its drift to settle when the music pauses, or pick up again
# Everything that flows (backdrop, wave, title) steps on one shared timer (see Beat):
# each redraw is the whole card, so they redraw together, and GTK's frame clock (the
# screen's 120 Hz) isn't kept running.
ANIMATION_FPS = 20  # each frame costs GTK ~3.5 ms of CPU, whatever moved
MARQUEE_REST = 2.5   # s a too-long title rests before scrolling
MARQUEE_SPEED = 28   # px/s
MARQUEE_GAP = 40     # px between the title and its following copy
MARQUEE_FADE = 18    # px over which it fades at the edges


def fade_stops(*points) -> list:
    """Gsk.ColorStops for an alpha mask: (offset, alpha) pairs."""
    stops = []
    for offset, alpha in points:
        stop = Gsk.ColorStop()
        stop.offset, stop.color = offset, Gdk.RGBA(red=0, green=0, blue=0, alpha=alpha)
        stops.append(stop)
    return stops


class Beat:
    """One timer driving everything that flows, ANIMATION_FPS times a second. They all
    step on the same tick, so the card is redrawn once for all of them; and as none of
    them hooks the frame clock, GTK only runs a frame when there's something to draw,
    not at the screen's 120 Hz. A stepper is fn(now) -> bool, now in µs (monotonic);
    False drops it. With none left, the timer stops."""

    def __init__(self, fps: int):
        self.interval = round(1000 / fps)
        self.steppers = []
        self.timer = 0

    def join(self, fn):
        if fn not in self.steppers:
            self.steppers.append(fn)
        if not self.timer:
            self.timer = GLib.timeout_add(self.interval, self.step)

    def leave(self, fn):
        if fn in self.steppers:
            self.steppers.remove(fn)
        if not self.steppers and self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0

    def step(self):
        now = GLib.get_monotonic_time()
        self.steppers = [fn for fn in self.steppers if fn(now)]
        if self.steppers:
            return GLib.SOURCE_CONTINUE
        self.timer = 0
        return GLib.SOURCE_REMOVE


BEAT = Beat(ANIMATION_FPS)


class Moving(Gtk.Widget):
    """Its one child, shifted sideways and scaled about its centre on springs (no
    overshoot: GLIDE), drawn through a snapshot transform so nothing around it moves."""

    __gtype_name__ = "MarsMediaMoving"

    def __init__(self, child: Gtk.Widget, **kw):
        super().__init__(layout_manager=Gtk.BinLayout(), **kw)
        child.set_parent(self)
        self.child = child
        self.x = Spring.feel(GLIDE, 0.0)
        self.scale = Spring.feel(GLIDE, 1.0)
        self.tick = None
        self.last = None

    def do_dispose(self):
        self.settle()
        if self.child is not None:
            self.child.unparent()
            self.child = None

    def dart(self, direction: int, px: float = 6.0) -> None:
        """A quick shove that way and back: with critical damping, a kick of speed
        v peaks at v / (w e), so this one peaks at px."""
        self.x.speed += direction * px * math.sqrt(self.x.k) * math.e
        self.run()

    def pop(self, start: float = 0.72) -> None:
        """Grow back into place from smaller (a glyph that just changed)."""
        self.scale.jump(start)
        self.scale.target = 1.0
        self.run()

    def set_scale(self, scale: float, animate: bool = True) -> None:
        if not animate:
            self.scale.jump(scale)
            self.queue_draw()
            return
        if scale != self.scale.target or self.tick is not None:
            self.scale.target = scale
            self.run()

    def settle(self) -> None:
        """Jump to where it's going (a hidden panel has no frames to finish on)."""
        if self.tick is not None:
            self.remove_tick_callback(self.tick)
            self.tick = None
        self.x.jump(0.0)
        self.scale.jump(self.scale.target)

    def run(self) -> None:
        if self.tick is None:
            self.last = None
            self.tick = self.add_tick_callback(self.on_tick)

    def on_tick(self, _widget, clock) -> bool:
        now = clock.get_frame_time() / 1e6
        dt = min(0.05, now - self.last) if self.last else 1 / 60
        self.last = now
        moving = self.x.step(dt) | self.scale.step(dt)
        self.queue_draw()
        if moving:
            return GLib.SOURCE_CONTINUE
        self.tick = None
        return GLib.SOURCE_REMOVE

    def do_snapshot(self, snap) -> None:
        x, s = self.x.value, self.scale.value
        if abs(x) < 1e-3 and abs(s - 1) < 1e-4:
            self.snapshot_child(self.child, snap)
            return
        w, h = self.get_width(), self.get_height()
        snap.save()
        snap.translate(Graphene.Point().init(w / 2 + x, h / 2))
        snap.scale(s, s)
        snap.translate(Graphene.Point().init(-w / 2, -h / 2))
        self.snapshot_child(self.child, snap)
        snap.restore()


class Backdrop(Gtk.Widget):
    """The card's background, Apple Music's way: copies of the cover at
    different sizes, each turning slowly about its own drifting point, blurred
    so only its colours are left, flowing. It flows with the music: settling
    to a stop when it pauses (and then costing nothing), picking up when it
    plays. A new cover crossfades in. The blur is done once, on the small
    source, not on every frame."""

    def __init__(self):
        super().__init__(css_classes=["backdrop"], can_target=False, overflow=Gtk.Overflow.HIDDEN)
        self.cover = None  # (whole, soft-edged) textures, see backdrop_images()
        self.old = None    # the one fading out
        self.changed = 0.0
        self.playing = False
        self.clock = 0.0   # the drift's own time: runs at `rate` times real time
        self.rate = 0.0
        self.last = 0
        self.moving = False

    def blending(self) -> bool:
        return time.monotonic() - self.changed < BACKDROP_FADE

    def wake(self):
        if not self.moving:
            self.moving, self.last = True, 0
            BEAT.join(self.step)

    def set_playing(self, playing: bool):
        self.playing = playing
        self.wake()

    def set_cover(self, textures, fade: bool = True):
        """A new cover, blending in over the old one (or at once: the panel just opened,
        and its own entrance is the motion)."""
        if textures is self.cover:
            return
        self.old, self.cover = self.cover, textures
        self.changed = time.monotonic() - (0 if fade else BACKDROP_FADE)
        self.wake()

    def clear(self):
        """Stop flowing and let go of the covers (the panel closed)."""
        BEAT.leave(self.step)
        self.cover = self.old = None
        self.moving, self.playing, self.rate = False, False, 0.0

    def step(self, now: int) -> bool:
        dt = (now - self.last) / 1e6 if self.last else 0.0
        self.last = now
        self.rate += ((1.0 if self.playing else 0.0) - self.rate) * min(1.0, dt / BACKDROP_EASE)
        self.clock += self.rate * dt
        self.queue_draw()
        if not self.playing and self.rate < 0.01 and not self.blending():  # settled: draw nothing more
            self.rate, self.moving = 0.0, False
            return False
        return True

    def layers(self, snapshot, textures):
        w, h = self.get_width(), self.get_height()
        side, t = max(w, h), self.clock
        for i, (size, spin, orbit, phase) in enumerate(BACKDROP_LAYERS):
            snapshot.save()
            snapshot.translate(Graphene.Point().init(
                w / 2 + orbit * w * math.sin(t * 0.07 * (i + 1) + phase),
                h / 2 + orbit * h * math.cos(t * 0.05 * (i + 1) + phase)))
            snapshot.rotate(phase * 60 + t * spin)
            d = side * size
            snapshot.append_scaled_texture(textures[min(i, 1)], Gsk.ScalingFilter.TRILINEAR,
                                           Graphene.Rect().init(-d / 2, -d / 2, d, d))
            snapshot.restore()

    def do_snapshot(self, snapshot):
        if not (self.cover or self.old) or self.get_width() <= 0:
            return
        p = min(1.0, (time.monotonic() - self.changed) / BACKDROP_FADE)
        if p >= 1:
            self.old = None
        snapshot.push_blur(BACKDROP_LIVE_BLUR)
        if self.old:  # under the new one; fading itself only if nothing replaces it
            snapshot.push_opacity(1.0 if self.cover else 1 - p)
            self.layers(snapshot, self.old)
            snapshot.pop()
        if self.cover:
            snapshot.push_opacity(p)
            self.layers(snapshot, self.cover)
            snapshot.pop()
        snapshot.pop()


class FadeEdges(Gtk.Widget):
    """Its child, fading out toward its top and bottom edges, so lyrics scrolling
    past dissolve instead of being cut off mid-line."""

    def __init__(self, child: Gtk.Widget, fade: float):
        super().__init__(layout_manager=Gtk.BinLayout())
        self.fade = fade
        child.set_parent(self)

    def do_snapshot(self, snapshot):
        w, h = self.get_width(), self.get_height()
        if h <= 0:
            return
        f = min(self.fade / h, 0.5)
        snapshot.push_mask(Gsk.MaskMode.ALPHA)
        snapshot.append_linear_gradient(Graphene.Rect().init(0, 0, w, h), Graphene.Point().init(0, 0),
                                        Graphene.Point().init(0, h), fade_stops((0, 0), (f, 1), (1 - f, 1), (1, 0)))
        snapshot.pop()
        self.snapshot_child(self.get_first_child(), snapshot)
        snapshot.pop()


class Marquee(Gtk.Widget):
    """One line of text that, when it doesn't fit, scrolls sideways the way
    Apple's Now Playing does: it rests, glides left until a second copy has
    taken its place, then rests again. The edge it's sliding past fades out."""

    def __init__(self, *css_classes: str):
        super().__init__(hexpand=True, overflow=Gtk.Overflow.HIDDEN)
        self.copies = [Gtk.Label(css_classes=list(css_classes), xalign=0) for _ in range(2)]
        for label in self.copies:
            label.set_parent(self)
        self.text_w = 0
        self.offset = 0.0
        self.since = None   # frame time this glide began
        self.gliding = False
        self.rest = 0       # timeout while resting

    def set_label(self, text: str):
        if text == self.copies[0].get_label():
            return
        for label in self.copies:
            label.set_label(text)
        self.halt()
        self.queue_resize()

    def halt(self):
        BEAT.leave(self.step)
        if self.rest:
            GLib.source_remove(self.rest)
        self.gliding, self.rest = False, 0
        self.offset = 0.0

    def rest_then_glide(self):
        self.rest = GLib.timeout_add(int(MARQUEE_REST * 1000), self.glide)

    def glide(self):
        self.rest, self.since, self.gliding = 0, None, True
        BEAT.join(self.step)
        return GLib.SOURCE_REMOVE

    def overflows(self) -> bool:
        return self.text_w > self.get_width() > 0

    def do_measure(self, orientation, for_size):
        if orientation == Gtk.Orientation.HORIZONTAL:
            return 0, 0, -1, -1  # takes the width it's given; never widens the card
        mn, nat, _, _ = self.copies[0].measure(orientation, -1)
        return mn, nat, -1, -1

    def do_size_allocate(self, width, height, baseline):
        self.text_w = self.copies[0].measure(Gtk.Orientation.HORIZONTAL, -1)[1]
        for i, label in enumerate(self.copies):
            x = -self.offset + i * (self.text_w + MARQUEE_GAP)
            label.allocate(max(self.text_w, width), height, baseline,
                           Gsk.Transform().translate(Graphene.Point().init(x, 0)))
        overflow = self.text_w > width
        self.copies[1].set_child_visible(overflow)
        if overflow and not (self.gliding or self.rest):
            self.rest_then_glide()
        elif not overflow and (self.gliding or self.rest):
            self.halt()

    def step(self, now: int) -> bool:
        if self.since is None:
            self.since = now
        self.offset = (now - self.since) / 1e6 * MARQUEE_SPEED
        if self.offset >= self.text_w + MARQUEE_GAP:  # the copy now sits where the text began
            self.offset, self.gliding = 0.0, False
            self.queue_allocate()
            self.rest_then_glide()
            return False
        self.queue_allocate()
        return True

    def do_snapshot(self, snapshot):
        w, h = self.get_width(), self.get_height()
        if not self.overflows():
            for label in self.copies:
                self.snapshot_child(label, snapshot)
            return
        fade = min(MARQUEE_FADE / w, 0.5)
        left = fade if self.offset > 0 else 0  # the left edge fades only while text slides past it
        snapshot.push_mask(Gsk.MaskMode.ALPHA)
        snapshot.append_linear_gradient(Graphene.Rect().init(0, 0, w, h), Graphene.Point().init(0, 0),
                                        Graphene.Point().init(w, 0),
                                        fade_stops((0, 0 if left else 1), (left, 1), (1 - fade, 1), (1, 0)))
        snapshot.pop()
        for label in self.copies:
            self.snapshot_child(label, snapshot)
        snapshot.pop()
