"""The dictation pill's states and motion (the package's docstring says what it shows)."""

import bisect
import math
import sys
import time

import cairo
from gi.repository import GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.motion import (AURA, ENTER, GLIDE, SNAP, VOICE, WOBBLE, Envelope, Presence,
                                      Spring, Ticker)
from mars_shell.shared.tokens import SHADOW_ROOM
from mars_shell.shared.window import layer_window, set_margin

from .pill import (BARS_SPAN, CAPTION_GAP, HEIGHT, PAD, STOP_ROOM, Aura, Pill)

BOTTOM = 112          # screen bottom to the pill's bottom edge: where the OSD sits
ROOM_X = 90           # either side of the widest pill: the glow and the shadow
ROOM_TOP = 40         # above the pill: the glow
ROOM_BOTTOM = SHADOW_ROOM[2]
MAX_W = 380           # the widest message
LIFT = 6

# widths, px
W_LISTEN = BARS_SPAN + 2 * PAD + 8
W_WORK = BARS_SPAN + 2 * PAD - 4
W_DONE = HEIGHT       # a circle
CAPTION_S = 1.8       # "Hands-free" shows this long
DONE_S = 0.55         # the check, before it sinks away
MESSAGE_S = 1.9

# the mic's level: RMS -> dB -> 0..1 over this range (below the floor: silence)
FLOOR_DB, TOP_DB = -52.0, -16.0
CURVE = 0.7           # lifts the quiet end, so soft speech still moves the bars
FLOW = 0.045          # s each bar out from the centre lags the one inside it

MESSAGES = {
    "muted": ("microphone-disabled-symbolic", "Microphone is muted", "fg"),
    "failed": ("dialog-warning-symbolic", "Couldn't type the text", "red"),
    "nothing-yet": ("edit-paste-symbolic", "Nothing dictated yet", "fg"),
}
LISTENING = ("listening", "loading", "hands-free")


def loudness(rms: float) -> float:
    db = 20 * math.log10(max(rms, 1e-9))
    x = (db - FLOOR_DB) / (TOP_DB - FLOOR_DB)
    return min(1.0, max(0.0, x)) ** CURVE


class DictatePanel(Panel):
    name = "dictate"

    def __init__(self, host):
        super().__init__(host)
        self.mode = None          # listening | loading | hands-free | working | done | message
        self.message = None       # (icon, text, color role) in message mode
        self.colors = None        # the theme mtime the colors are from
        self.started = time.monotonic()
        self.ticker = None
        self.width = Spring.feel(ENTER, W_LISTEN)
        self.voice = Envelope.feel(VOICE)   # the level the bars follow, 0..1
        self.aura = Envelope.feel(AURA)     # ...and the glow
        self.armed = Spring.feel(GLIDE)     # 1 while it can't hear yet: dim
        self.work = Spring.feel(GLIDE)      # 0 bars, 1 the writing ripple
        self.stop = Spring.feel(GLIDE)      # hands-free's stop mark
        self.caption = Spring.feel(GLIDE)   # "Hands-free"
        self.bars = Spring.feel(GLIDE, 1.0) # the bars' opacity (gone for a message, done)
        self.text = Spring.feel(GLIDE)      # a message's opacity
        self.check = Spring.feel(SNAP)      # the check, drawn 0..1
        self.glow = Spring.feel(GLIDE)      # the glow's strength, by state
        self.shake = Spring.feel(WOBBLE)    # px sideways
        self.trail = []           # (t, voice) for the last half second: the outward flow
        self.caption_w = 0.0

    # ── building ──

    def build(self):
        win = self.win = layer_window(self.host, "dictate", keyboard="none", anchors="b")
        set_margin(win, "b", BOTTOM - ROOM_BOTTOM)
        width, height = MAX_W + 2 * ROOM_X, ROOM_TOP + HEIGHT + ROOM_BOTTOM
        stage = Gtk.Overlay()
        stage.set_size_request(width, height)
        self.aura_view = Aura(self)
        stage.set_child(self.aura_view)
        self.pill = Pill(self)
        self.pill.set_halign(Gtk.Align.CENTER)
        self.pill.set_valign(Gtk.Align.START)
        self.pill.set_margin_top(ROOM_TOP)
        stage.add_overlay(self.pill)
        self.ticker = Ticker(self.pill, self.step)
        self.presence = Presence(stage, origin=(0.5, (ROOM_TOP + HEIGHT) / height), lift=LIFT,
                                 cache=False)  # it keeps moving while it comes in
        win.set_child(self.presence)
        win.connect("map", self.on_map)
        self.caption_w = self.pill.text_width("Hands-free")
        self.place()

    def on_preload(self):
        self.pill.warm_up()

    def on_map(self, win) -> None:
        if surface := win.get_surface():  # it never takes the pointer: clicks go through
            surface.set_input_region(cairo.Region())

    def on_hide(self):
        self.ticker.stop()
        self.mode = None
        self.trail.clear()

    # ── commands ──

    def on_command(self, args):
        if not args:
            return
        verb, rest = args[0], args[1:]
        if verb == "state" and rest:
            self.set_state(rest[0])
        elif verb == "level" and rest:
            if self.mode in LISTENING:
                try:
                    value = loudness(float(rest[0]))
                except ValueError:
                    return
                self.voice.target = self.aura.target = value
                if self.mode == "loading":  # it hears: it's ready, whatever the state said
                    self.armed.target = 0.0
        elif verb == "learned" and len(rest) >= 2:
            self.say(("emblem-ok-symbolic", f"Learned “{rest[1]}”", "fg"))
        elif verb == "done":
            self.finish()
        elif verb == "hide":
            self.hide()
        elif verb != "live":
            print(f"mars-shell: dictate: no command {' '.join(args)!r}", file=sys.stderr, flush=True)

    def set_state(self, state: str) -> None:
        if state in MESSAGES:
            self.say(MESSAGES[state], shake=state == "failed")
            return
        if state not in LISTENING and state != "working":
            return
        fresh = self.mode not in LISTENING + ("working",) or not self.shown
        if state == self.mode:
            return
        if fresh:
            self.reset()
        previous, self.mode = self.mode, state
        self.armed.target = 1.0 if state == "loading" else 0.0
        if state == "working":
            self.work.target = 1.0
            self.stop.target = self.caption.target = 0.0
            self.voice.target = self.aura.target = 0.0
            self.glow.target = 0.55
            self.width.target = W_WORK
        else:
            self.work.target = 0.0
            self.glow.target = 1.0
            if state == "hands-free":
                self.stop.target = 1.0
                if previous != "hands-free":
                    self.caption.target = 1.0
                    self.once(int(CAPTION_S * 1000), self.drop_caption)
            self.width.target = self.wanted_width()
        self.appear()

    def reset(self) -> None:
        """A dictation starting from nothing: the springs where a fresh pill begins."""
        self.recolor()
        self.width.jump(W_LISTEN)
        for spring in (self.voice, self.aura):
            spring.jump(0.0)
        for spring in (self.work, self.stop, self.caption, self.text, self.check, self.glow,
                       self.shake, self.armed):
            spring.jump(0.0)
        self.bars.jump(1.0)
        self.message = None
        self.trail.clear()

    def wanted_width(self) -> float:
        if self.mode == "hands-free":
            return W_LISTEN + STOP_ROOM + self.caption.target * (self.caption_w + CAPTION_GAP)
        return W_LISTEN

    def drop_caption(self) -> None:
        self.caption.target = 0.0
        if self.mode == "hands-free":
            self.width.target = self.wanted_width()
            self.animate()

    def finish(self) -> None:
        """The text went in: gather into a circle, draw the check, sink away."""
        if not self.shown or self.mode == "message":
            return
        self.mode = "done"
        self.bars.target = 0.0
        self.work.target = 1.0
        self.stop.target = self.caption.target = 0.0
        self.width.target = W_DONE
        self.check.jump(0.0)
        self.check.target = 1.0
        self.glow.target = 0.0
        self.aura.jump(max(self.aura.value, 0.6))  # a last little swell
        self.animate()
        self.once(int(DONE_S * 1000), lambda: self.mode == "done" and self.hide())

    def say(self, message, shake: bool = False) -> None:
        """A short message in the pill, then away."""
        if not self.shown:
            self.reset()
        self.mode = "message"
        self.message = message
        self.recolor()
        self.bars.target = 0.0
        self.text.jump(0.0)
        self.text.target = 1.0
        self.stop.target = self.caption.target = self.check.target = 0.0
        self.glow.target = 0.0
        self.width.target = min(MAX_W, self.pill.message_width(message[1]))
        if shake:
            self.shake.speed += 260.0
        self.appear()
        self.once(int(MESSAGE_S * 1000), lambda: self.mode == "message" and self.message is message
                  and self.hide())

    def appear(self) -> None:
        if not self.shown:
            self.show()  # Panel.show: maps it, Presence brings it in
        self.animate()

    def recolor(self) -> None:
        theme = self.host.theme
        theme.reload()
        if theme.mtime != self.colors:
            self.colors = theme.mtime
            self.pill.recolor({name: theme.color(name) for name in
                               ("fg", "accent", "purple", "teal", "red", "accent_dim")})

    # ── motion ──

    def animate(self) -> None:
        if self.shown:
            self.ticker.run()

    def step(self, dt: float) -> bool:
        for spring in (self.width, self.voice, self.aura, self.armed, self.work, self.stop,
                       self.caption, self.bars, self.text, self.check, self.glow, self.shake):
            spring.step(dt)
        now = time.monotonic()
        self.trail.append((now, self.voice.value))
        while self.trail and self.trail[0][0] < now - 0.6:
            self.trail.pop(0)
        self.presence.set_shift(self.shake.value, 0.0)
        self.place()
        self.pill.queue_draw()
        self.aura_view.queue_draw()
        return self.shown  # always something alive while it shows (breathing, the ripple)

    def voice_at(self, ago: float) -> float:
        """The bars' level `ago` s back (the outward flow), interpolated."""
        if not self.trail:
            return self.voice.value
        t = self.trail[-1][0] - ago
        times = [p[0] for p in self.trail]
        i = bisect.bisect_left(times, t)
        if i <= 0:
            return self.trail[0][1]
        if i >= len(self.trail):
            return self.trail[-1][1]
        (t0, v0), (t1, v1) = self.trail[i - 1], self.trail[i]
        return v0 + (v1 - v0) * ((t - t0) / (t1 - t0) if t1 > t0 else 0.0)

    def place(self) -> None:
        self.pill.set_size_request(max(HEIGHT, round(self.width.value)), HEIGHT)

    def clock(self) -> float:
        return time.monotonic() - self.started
