"""The OSD pop-up: a glass pill near the bottom of the screen. Commands come from the host
(`mars-shell send osd volume up`: on_command); a worker thread does them in order and
hands each result back to be shown. Volume and mic are the exception: they go through
the host's WirePlumber client (shared/audio.py) right here on the main thread, which is
quicker than the thread's wpctl ever was; wpctl stays their fallback. It never takes the
keyboard and leaves on a timer.
"""

import math
import queue
import sys
import threading
import time

import cairo
from gi.repository import GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.audio import Audio
from mars_shell.shared.motion import GLIDE, POP, SNAP, WOBBLE, Presence, Spring
from mars_shell.shared.window import layer_window, set_margin

from .actions import ACTIONS, MIXED, act, set_level
from .pill import BAR_END, BAR_X0, SLASHED, Pill, base_of

PILL_W, PILL_H = 264, 50  # the pill at rest, logical px
ROOM_X = 52          # around it: room to stretch into (STRETCH_MAX) and for its shadow
ROOM_TOP, ROOM_BOTTOM = 24, 48  # the shadow falls down (tokens.SHADOW)
BOTTOM = 112         # from the screen's bottom edge to the pill's
LIFT = 6             # px it rises as it comes in (and sinks as it goes)
HOLD = 1.5           # s it stays after the last change

# the OSD's own feels, as (response s, damping); the rest are shared.motion's
STRETCH = (0.275, 0.37)  # the rubber band: bouncy on the way back
TRACK = (0.168, 1.0)     # the bar under a finger: follows it closely, still not a jump
STRETCH_KICK = 230   # px/s each push past the end adds
STRETCH_MAX = 16     # px the pill can stretch, however hard it's pushed
POP_KICK = 4.4       # 1/s: ~11% bigger (on) or smaller (off) at the peak
WOBBLE_KICK = 2.8    # rad/s: ~4 degrees each way at first
ICON_HIT = 46        # px from the left that count as tapping the icon
SCROLL = 0.03        # level per scroll step


class OsdPanel(Panel):
    name = "osd"

    def __init__(self, host):
        super().__init__(host)
        self.state = None         # the pop-up showing (actions.py's dict, plus base/slashed)
        self.colors = None        # the theme's mtime the pill's colors are from
        self.hide_at = 0.0
        self.hide_pending = False
        self.tick_id = 0
        self.last_frame = None
        self.bar = Spring.feel(GLIDE)          # the level, 0..1
        self.stretch = Spring.feel(STRETCH)    # px past rest, toward push_dir (+1 right, -1 left)
        self.push_dir = 1
        self.mute = Spring.feel(GLIDE)         # the speaker's slash, the bar dimming
        self.fade = Spring.feel(GLIDE, 1.0)    # new contents fading in
        self.slash = Spring.feel(SNAP)         # an icon's slash, the padlock's shackle
        self.pop = Spring.feel(POP)            # icon scale - 1
        self.wobble = Spring.feel(WOBBLE)      # icon tilt, radians
        self.grow = Spring.feel(GLIDE)         # the bar thickening under the pointer
        self.hovered = False
        self.drag = None    # {"x": start x, "icon": began on the icon, "moved": bool}
        self.wanted = None  # (control, value, unmute) the bar was dragged to, for the worker
        self.wanted_lock = threading.Lock()
        self.jobs = queue.Queue()

    # ── building ──

    def build(self):
        win = self.win = layer_window(self.host, "osd", keyboard="none", anchors="b")
        set_margin(win, "b", BOTTOM - ROOM_BOTTOM)
        # no monitor set: Hyprland puts it on the focused one each time it appears

        height = ROOM_TOP + PILL_H + ROOM_BOTTOM
        stage = Gtk.Box()
        stage.set_size_request(PILL_W + 2 * ROOM_X, height)
        self.pill = Pill(self)
        self.pill.set_halign(Gtk.Align.START)
        self.pill.set_valign(Gtk.Align.START)
        stage.append(self.pill)
        # it rises out of, and sinks back toward, the middle of its bottom edge
        self.presence = Presence(stage, origin=(0.5, (ROOM_TOP + PILL_H) / height), lift=LIFT,
                                 cache=False)  # its bar keeps gliding while it enters
        win.set_child(self.presence)

        hover = Gtk.EventControllerMotion()
        hover.connect("enter", lambda *_: self.on_hover(True))
        hover.connect("leave", lambda *_: self.on_hover(False))
        self.pill.add_controller(hover)
        drag = Gtk.GestureDrag()  # mouse and touch alike
        drag.connect("drag-begin", self.on_drag_begin)
        drag.connect("drag-update", self.on_drag_update)
        drag.connect("drag-end", self.on_drag_end)
        self.pill.add_controller(drag)
        scroll = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL)
        scroll.connect("scroll", self.on_scroll)
        self.pill.add_controller(scroll)
        self.place()
        win.connect("map", self.on_map)
        threading.Thread(target=self.worker, name="osd", daemon=True).start()

    def on_preload(self):
        self.pill.warm_up()

    def on_map(self, win) -> None:
        # the pill takes the pointer; the room around it lets clicks through
        if surface := win.get_surface():
            surface.set_input_region(cairo.Region(cairo.RectangleInt(ROOM_X, ROOM_TOP, PILL_W, PILL_H)))

    def on_hide(self):
        self.hide_pending = False
        self.hovered = False
        self.drag = None
        if self.tick_id:  # an unmapped widget gets no more frames: settle now
            self.pill.remove_tick_callback(self.tick_id)
            self.tick_id = 0
        self.grow.target = self.stretch.target = 0.0
        for spring in self.springs():
            spring.jump(spring.target)
        self.place()

    # ── commands: done in order on the worker, shown on the main thread ──

    def on_command(self, args):
        if not args or args[0] not in ACTIONS:
            print(f"mars-shell: osd: no command {' '.join(args)!r}", file=sys.stderr, flush=True)
            return
        args = list(args)
        if args[0] in MIXED:  # through WirePlumber, here; wpctl on the worker if it can't
            audio = Audio.shared()
            audio.when_ready(lambda: self.act_here(args, audio), lambda: self.jobs.put(args))
            return
        self.jobs.put(args)

    def act_here(self, args: list[str], audio: Audio) -> None:
        for state in act(args, mixer=audio):
            self.present(state)

    def worker(self) -> None:
        done = None
        while True:
            args = self.jobs.get()
            if args is None:  # the bar was dragged: set only its latest level
                with self.wanted_lock:
                    wanted = self.wanted
                if wanted and wanted != done:
                    set_level(*wanted)
                    done = wanted
                continue
            done = None
            for state in act(args):
                GLib.idle_add(self.present, state)

    # ── showing ──

    def present(self, state: dict) -> bool:
        if self.drag and self.state and state.get("control") == self.state.get("control"):
            return GLib.SOURCE_REMOVE  # the finger has the bar
        appearing = not self.shown
        old = self.state
        state["base"], state["slashed"] = base_of(state)
        self.state = state
        if appearing:
            self.recolor()
        same = (old is not None and not appearing
                and (old["kind"], old["base"]) == (state["kind"], state["base"]))

        # the slash draws in for off, pulls back for on (or the shackle opens / shuts)
        if state["base"] in SLASHED.values() or state["base"] == "padlock":
            target = 1.0 if state["slashed"] else 0.0
            if not same:
                self.slash.jump(1.0 - target)
            if self.slash.target != target:  # a real toggle: the icon reacts
                # off is the slash drawing in, or the shackle shutting
                self.react(off=state["slashed"] != (state["base"] == "padlock"))
            self.slash.target = target

        if state["kind"] == "level":
            if not same:  # appear at where it was, then glide to where it is
                before = state.get("before")
                self.bar.jump(before if before is not None else state["value"])
            self.bar.target = state["value"]
            if not same:
                self.mute.jump(1.0 if state["muted"] else 0.0)
            self.mute.target = 1.0 if state["muted"] else 0.0
            if state["push"]:
                if state["push"] != self.push_dir:
                    self.stretch.jump(0.0)
                self.push_dir = state["push"]
                self.stretch.speed += STRETCH_KICK
        if appearing:
            self.fade.jump(1.0)
            self.stretch.jump(0.0)
            self.show()  # (Panel.show: maps it and brings it in through self.presence)
        elif not same:  # a different pill's contents: fade them in
            self.fade.jump(0.0)
            self.fade.target = 1.0
        self.animate()
        self.pill.queue_draw()
        self.keep()
        return GLib.SOURCE_REMOVE

    def recolor(self) -> None:
        theme = self.host.theme
        theme.reload()
        if theme.mtime != self.colors:
            self.colors = theme.mtime
            self.pill.recolor(theme.color("fg"))

    def react(self, off: bool) -> None:
        """Kick the icon: pressed in with a head-shake for off, popped out for on.
        Kicks add to whatever motion is already there, so fast taps blend."""
        if off:
            self.pop.speed -= POP_KICK
            self.wobble.speed += WOBBLE_KICK if self.wobble.value <= 0 else -WOBBLE_KICK
        else:
            self.pop.speed += POP_KICK

    def keep(self) -> None:
        """Stay for HOLD from now."""
        self.hide_at = time.monotonic() + HOLD
        if not self.hide_pending and self.shown:
            self.hide_pending = True
            self.once(int(HOLD * 1000), self.maybe_hide)

    def maybe_hide(self) -> None:
        self.hide_pending = False
        if self.hovered or self.drag:  # it's being used: stay
            self.hide_at = time.monotonic() + HOLD
        left = self.hide_at - time.monotonic()
        if left > 0.02:
            self.hide_pending = True
            self.once(int(left * 1000) + 1, self.maybe_hide)
            return
        self.hide()

    # ── touch ──

    def control(self) -> str | None:
        return self.state.get("control") if self.state and self.shown else None

    def on_hover(self, inside: bool) -> None:
        self.hovered = inside
        if not self.drag:
            self.grow.target = 0.5 if inside and self.control() else 0.0
            self.animate()
        if not inside:
            self.keep()

    def level_at(self, x: float) -> tuple[float, float]:
        """The level at x on the bar, and how far past either end x is (px, signed)."""
        x0, x1 = BAR_X0, self.pill.get_width() - BAR_END
        if x < x0:
            return 0.0, x - x0
        if x > x1:
            return 1.0, x - x1
        return (x - x0) / (x1 - x0), 0.0

    def on_drag_begin(self, _gesture, x: float, _y: float) -> None:
        if not self.control():
            self.drag = None
            return
        self.drag = {"x": x, "icon": x < ICON_HIT, "moved": False}
        self.grow.target = 1.0
        self.animate()
        if not self.drag["icon"]:
            self.bar.set_feel(TRACK)
            self.drag_to(x)

    def on_drag_update(self, _gesture, dx: float, _dy: float) -> None:
        if not self.drag:
            return
        if abs(dx) > 4:
            self.drag["moved"] = True
        if not self.drag["icon"] or self.drag["moved"]:
            if self.drag["icon"]:  # began on the icon but slid onto the bar
                self.drag["icon"] = False
                self.bar.set_feel(TRACK)
            self.drag_to(self.drag["x"] + dx)

    def on_drag_end(self, _gesture, _dx: float, _dy: float) -> None:
        drag, self.drag = self.drag, None
        if not drag:
            return
        if drag["icon"] and not drag["moved"] and self.control() == "volume":
            self.on_command(["volume", "mute"])
        self.bar.set_feel(GLIDE)
        self.stretch.target = 0.0  # let go past the end: it springs back
        self.grow.target = 0.5 if self.hovered else 0.0
        self.animate()
        self.keep()

    def drag_to(self, x: float) -> None:
        value, past = self.level_at(x)
        if past:  # held past the end: the pill stretches after the pointer, resisting
            self.push_dir = 1 if past > 0 else -1
            self.stretch.jump(abs(past) * 0.45)
        else:
            self.stretch.target = 0.0
        self.set_bar(value)

    def on_scroll(self, _ctrl, _dx: float, dy: float) -> bool:
        if not self.control():
            return False
        value = self.bar.target - dy * SCROLL
        if value > 1 or value < 0:  # scrolled past the end: the same stretch as a key
            direction = 1 if value > 1 else -1
            if direction != self.push_dir:
                self.stretch.jump(0.0)
            self.push_dir = direction
            self.stretch.speed += STRETCH_KICK * min(1.0, abs(dy))
        self.set_bar(min(1.0, max(0.0, value)))
        self.keep()
        return True

    def set_bar(self, value: float) -> None:
        st = self.state
        unmute = bool(st.get("muted")) and value > 0
        if unmute:  # dragging the volume up unmutes, as on a phone
            st["muted"] = False
            self.mute.target = 0.0
        st["value"] = self.bar.target = value
        audio = Audio.shared()
        if st["control"] == "volume" and audio.ready:
            set_level("volume", value, unmute, mixer=audio)
        else:
            with self.wanted_lock:
                self.wanted = (st["control"], value, unmute)
            self.jobs.put(None)
        self.animate()

    # ── motion ──

    def springs(self) -> tuple[Spring, ...]:
        return (self.bar, self.stretch, self.mute, self.fade, self.slash, self.grow,
                self.pop, self.wobble)

    def animate(self) -> None:
        if not self.tick_id and self.shown:
            self.last_frame = None
            self.tick_id = self.pill.add_tick_callback(self.tick)

    def tick(self, widget, clock) -> bool:
        now = clock.get_frame_time() / 1e6
        dt = min(0.05, now - self.last_frame) if self.last_frame else 1 / 60
        self.last_frame = now
        moving = False
        for spring in self.springs():
            moving |= spring.step(dt)
        # a slash pulling back is gone once it reaches nothing: stop it there, or its
        # undershoot's rebound would draw a stub of it again (the padlock keeps its bounce)
        if (self.slash.target == 0 and self.slash.value <= 0
                and self.state and self.state["base"] != "padlock"):
            self.slash.jump(0.0)
        self.place()
        widget.queue_draw()
        if not moving:
            self.tick_id = 0
            return GLib.SOURCE_REMOVE
        return GLib.SOURCE_CONTINUE

    def place(self) -> None:
        """Size and place the pill for the current stretch: longer toward the push and
        a little thinner, like a rubber band; its far end stays put, and the bounce
        back squashes it a touch rather than stretching it the other way."""
        s = STRETCH_MAX * math.tanh(self.stretch.value / STRETCH_MAX)
        w, h = PILL_W + s, PILL_H - 0.18 * s
        x = ROOM_X if self.push_dir > 0 else ROOM_X - s
        self.pill.set_size_request(round(w), round(h))
        self.pill.set_margin_start(round(x))
        self.pill.set_margin_top(round(ROOM_TOP + (PILL_H - h) / 2))
