"""The dictation pill's states and motion (the package's docstring says what it shows)."""

import math
import sys
import time

import cairo
from gi.repository import GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.motion import (AURA, ENTER, FADE, GLIDE, SNAP, SYLLABLE, TRACK, WOBBLE,
                                      Envelope, Presence, Spring, Ticker)
from mars_shell.shared.tokens import SHADOW_ROOM
from mars_shell.shared.window import layer_window, set_margin

from . import store
from .pill import (BARS, BARS_SPAN, CAPTION_GAP, HEIGHT, PAD, STOP_ROOM, TEXT_GAP, Aura, Pill)

BOTTOM = 112          # screen bottom to the pill's bottom edge: where the OSD sits
ROOM_X = 90           # either side of the widest pill: the glow and the shadow
ROOM_TOP = 40         # above the pill: the glow
ROOM_BOTTOM = SHADOW_ROOM[2]
MAX_W = 480           # the widest it gets (a message, or words)
TEXT_MAX = 300        # px of words it shows; older ones slide off its left
LIFT = 6

# widths, px
W_LISTEN = BARS_SPAN + 2 * PAD + 8
W_WORK = BARS_SPAN + 2 * PAD - 4
W_DONE = HEIGHT       # a circle
CAPTION_S = 1.8       # "Hands-free" shows this long
DONE_S = 0.6          # the check, before it sinks away...
CHECK_AFTER_S = 0.12  # ...drawn once the bars and words have faded
MESSAGE_S = 1.9
LEARNED_S = 5.0       # "Learned …" with its Undo stays this long (longer while the pointer's on it)

# The mic's level, RMS -> 0..1: dB above the room's own noise, which differs a lot between
# mics and rooms (this laptop's sits near -35 dB; a fixed floor had the bars dancing to it).
# The floor is the quiet end of the last few seconds (the gaps between words are the room),
# learned as it listens. A fresh mic stream can open with chunks of exact zeros and a ramp
# up from them (-180, -75, -50 dB, measured): taking those for the room's floor put every
# bar at full for a minute, so they're left out.
ABOVE_DB = 5.0        # this far over the noise is still silence...
RANGE_DB = 24.0       # ...and this much more is a full bar
FLOOR_S = 4.0         # the floor is from this long...
FLOOR_SHARE = 0.15    # ...the level this share of it was quieter than
ZERO_DB = -90.0       # quieter than this isn't a room, it's a stream with nothing in it yet
RAMP = 3              # chunks a stream takes to open (after its zeros): not the room either
CURVE = 0.8           # lifts the quiet end a little
SLOT = 0.065          # s of voice each bar shows: they scroll by, newest on the right

MESSAGES = {
    "muted": ("microphone-disabled-symbolic", "Microphone is muted", "fg"),
    "failed": ("dialog-warning-symbolic", "Couldn't type the text", "red"),
    "nothing-yet": ("edit-paste-symbolic", "Nothing dictated yet", "fg"),
    "failed-undo": ("dialog-warning-symbolic", "Couldn't undo it", "red"),
}
LISTENING = ("listening", "loading", "hands-free")


def decibels(rms: float) -> float:
    return 20 * math.log10(max(rms, 1e-9))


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
        self.voice = Envelope.feel(SYLLABLE)  # the level the bars draw, 0..1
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
        self.hover = Spring.feel(GLIDE)     # the pointer on a message's action chip
        self.action = None        # what a message's chip does (Undo), while it shows
        self.pointed = False      # the pointer is on the pill
        self.expired = False      # a message with an action is past its time (it waits for the pointer to leave)
        self.levels = []          # (time, dB) for the floor
        self.opening = RAMP       # chunks of the stream's start still to skip
        self.slots = {}           # slot number -> loudest voice in it (the scrolling bars)
        self.scroll = 0.0         # s of listening so far: what scrolls the bars
        self.words = ""           # the words so far (live)
        self.text_w = Spring.feel(ENTER)    # px of words showing
        self.text_x = Spring.feel(TRACK)    # px the words are slid left (the older ones gone)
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
        click = Gtk.GestureClick()
        click.connect("released", self.on_click)
        self.pill.add_controller(click)
        motion = Gtk.EventControllerMotion()
        motion.connect("motion", lambda _c, x, y: self.on_pointer(x, y))
        motion.connect("leave", lambda _c: self.on_pointer(None, None))
        self.pill.add_controller(motion)
        self.caption_w = self.pill.text_width("Hands-free")
        self.place()

    def on_preload(self):
        self.pill.warm_up()

    def on_map(self, win) -> None:
        self.clickable(False)

    def clickable(self, on: bool) -> None:
        """Clicks go through it, except to a message's action (Undo): then the pill takes
        them (at the width it's springing to)."""
        surface = self.win.get_surface() if self.win else None
        if surface is None:
            return
        region = cairo.Region()
        if on:
            w = round(self.width.target)
            x = (MAX_W + 2 * ROOM_X - w) // 2
            region = cairo.Region(cairo.RectangleInt(x, ROOM_TOP, w, HEIGHT))
        surface.set_input_region(region)

    def on_hide(self):
        self.ticker.stop()
        self.mode = None
        self.slots.clear()
        self.action = None
        self.pointed = self.expired = False
        self.clickable(False)

    def on_chip(self, x, y) -> bool:
        if self.mode != "message" or not self.action or x is None:
            return False
        chip = self.pill.chip(self.message, self.pill.get_width(), self.pill.get_height())
        return bool(chip) and chip[0] <= x <= chip[0] + chip[2] and chip[1] <= y <= chip[1] + chip[3]

    def on_pointer(self, x, y) -> None:
        self.pointed = x is not None
        on = self.on_chip(x, y)
        self.pill.set_cursor_from_name("pointer" if on else None)
        if self.hover.target != float(on):
            self.hover.target = float(on)
            self.animate()
        if not self.pointed and self.expired:
            self.message_over()

    def on_click(self, _gesture, _n, x, y) -> None:
        if self.on_chip(x, y):
            action, self.action = self.action, None
            action()

    def message_over(self) -> None:
        """A message's time is up: away, unless the pointer is on it (its Undo)."""
        if self.mode != "message":
            return
        if self.action and self.pointed:
            self.expired = True
            return
        self.hide()

    # ── commands ──

    def on_command(self, args):
        if not args:
            return
        self.ensure_built()  # (preloaded at startup; this covers a preload that failed)
        verb, rest = args[0], args[1:]
        if verb == "state" and rest:
            self.set_state(rest[0])
        elif verb == "level" and rest:
            if self.mode in LISTENING:
                try:
                    value = self.loudness(float(rest[0]))
                except ValueError:
                    return
                self.voice.target = self.aura.target = value
                if self.mode == "loading":  # it hears: it's ready, whatever the state said
                    self.armed.target = 0.0
        elif verb == "live":
            self.set_words(rest[0] if rest else "")
        elif verb == "learned" and len(rest) >= 2:
            self.learned(rest[0], rest[1])
        elif verb == "done":
            self.finish()
        elif verb == "hide":
            self.hide()
        else:
            print(f"mars-shell: dictate: no command {' '.join(args)!r}", file=sys.stderr, flush=True)

    def loudness(self, rms: float) -> float:
        """0..1: how far over the room's noise rms is (and the floor learned from it)."""
        db = decibels(rms)
        if db < ZERO_DB:
            return 0.0
        if self.opening:
            self.opening -= 1
            return 0.0
        now = time.monotonic()
        self.levels.append((now, db))
        while self.levels[0][0] < now - FLOOR_S:
            self.levels.pop(0)
        quiet = sorted(level for _, level in self.levels)
        floor = quiet[int(len(quiet) * FLOOR_SHARE)]
        x = (db - floor - ABOVE_DB) / RANGE_DB
        return min(1.0, max(0.0, x)) ** CURVE

    def set_words(self, text: str) -> None:
        """The words so far: the pill widens for them up to TEXT_MAX, then slides the older
        ones off its left."""
        if self.mode not in LISTENING + ("working",) or text == self.words:
            return
        self.words = text
        full = self.pill.set_words(text)
        if self.caption.target:  # words say more than the caption
            self.caption.target = 0.0
        self.text_w.target = min(TEXT_MAX, full)
        self.text_x.target = max(0.0, full - TEXT_MAX)
        self.width.target = self.wanted_width()
        self.animate()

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
            # it tightens for the ripple, unless words fill it: they stay as they were
            self.width.target = min(MAX_W, W_LISTEN + self.text_w.target + TEXT_GAP) if self.words else W_WORK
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
                       self.shake, self.armed, self.text_w, self.text_x):
            spring.jump(0.0)
        self.bars.jump(1.0)
        self.bars.set_feel(GLIDE)
        self.message = None
        self.action = None
        self.clickable(False)
        self.slots.clear()
        self.scroll = 0.0
        self.levels.clear()
        self.opening = RAMP
        self.words = ""
        self.pill.set_words("")

    def wanted_width(self) -> float:
        width = W_LISTEN + (self.text_w.target + TEXT_GAP if self.words else 0)
        if self.mode == "hands-free":
            width += STOP_ROOM + self.caption.target * (self.caption_w + CAPTION_GAP)
        return min(MAX_W, width)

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
        self.bars.set_feel(FADE)  # out of the way of the check, quickly
        self.bars.target = 0.0
        self.work.target = 1.0
        self.stop.target = self.caption.target = 0.0
        self.width.target = W_DONE
        self.check.jump(0.0)
        self.once(int(CHECK_AFTER_S * 1000), lambda: self.mode == "done" and setattr(self.check, "target", 1.0))
        self.glow.target = 0.0
        self.aura.jump(max(self.aura.value, 0.6))  # a last little swell
        self.animate()
        self.once(int(DONE_S * 1000), lambda: self.mode == "done" and self.hide())

    def learned(self, heard: str, meant: str) -> None:
        """A word learned from the user's fix, with Undo. Not over a dictation: the word
        list in the Dictation window has it anyway."""
        if self.shown and self.mode != "message":
            return

        def undo():
            try:
                store.forget_word(heard)
            except OSError as e:
                print(f"mars-shell: dictate: undo: {e}", file=sys.stderr, flush=True)
                self.say(MESSAGES["failed-undo"], shake=True)
                return
            self.say(("edit-undo-symbolic", f"Forgot “{meant}”", "fg"))

        self.say(("object-select-symbolic", f"Learned “{meant}”", "fg", "Undo"), action=undo, stay=LEARNED_S)

    def say(self, message, shake: bool = False, action=None, stay: float = MESSAGE_S) -> None:
        """A short message in the pill, then away. message: (icon, text, color role[,
        action's label]); action: what clicking that label does."""
        if not self.shown:
            self.reset()
        self.mode = "message"
        self.message = message
        self.action = action
        self.expired = False
        self.recolor()
        self.bars.target = 0.0
        self.words = ""
        self.text_w.jump(0.0)
        self.text.jump(0.0)
        self.text.target = 1.0
        self.stop.target = self.caption.target = self.check.target = 0.0
        self.glow.target = 0.0
        self.width.target = min(MAX_W, self.pill.message_width(message))
        self.hover.jump(0.0)
        if shake:
            self.shake.speed += 260.0
        self.appear()
        self.clickable(action is not None)
        self.once(int(stay * 1000), lambda: self.message is message and self.message_over())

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
                       self.caption, self.bars, self.text, self.check, self.glow, self.shake,
                       self.text_w, self.text_x, self.hover):
            spring.step(dt)
        if self.mode in LISTENING:  # the bars scroll only while it listens
            self.scroll += dt
            slot = int(self.scroll / SLOT)
            self.slots[slot] = max(self.slots.get(slot, 0.0), self.voice.value)
            for old in [k for k in self.slots if k < slot - BARS - 2]:
                del self.slots[old]
        self.presence.set_shift(self.shake.value, 0.0)
        self.place()
        self.pill.queue_draw()
        self.aura_view.queue_draw()
        return self.shown  # always something alive while it shows (breathing, the ripple)

    def bar(self, back: int) -> tuple[float, float]:
        """The bar `back` slots before the newest: (its voice, how far it has scrolled
        past its place, 0..1)."""
        now = self.scroll / SLOT
        return self.slots.get(int(now) - back, 0.0), now % 1.0

    def place(self) -> None:
        self.pill.set_size_request(max(HEIGHT, round(self.width.value)), HEIGHT)

    def clock(self) -> float:
        return time.monotonic() - self.started
