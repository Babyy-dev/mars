"""Notifications as they arrive: cards stacked under the bar's left end (where the
notification center opens), newest on top, at most MAX. Each comes in on the shared
entrance (Presence) and the others make room; hovering any of them holds them all.

Its own layer, sized to the stack, keyboard-less, so typing never stops for a toast;
only the cards themselves take clicks (input region)."""

import cairo
from gi.repository import GLib, Gtk

from mars_shell.shared.motion import Presence
from mars_shell.shared.tokens import SHADOW_PACKED_ROOM, SLIDE_MS
from mars_shell.shared.window import LIFT, WAYBAR_HEIGHT, layer_window, set_margin

from .card import Card

MAX = 3
WIDTH = 360
REFLOW_MS = SLIDE_MS  # the others moving down / closing up (a Revealer: no overshoot)
HOLD_AFTER_HOVER = 1500  # ms a toast still stays once the pointer leaves, at least


def card(note, handlers) -> Card:
    """A toast's card: small glass (the stack's tighter shadow) that moves (its blur is
    the layer's: theme.py)."""
    return Card(note, handlers, glass=True, lines=3, classes=("packed", "moves"))


class Toast:
    def __init__(self, note, handlers):
        self.note = note
        self.holder = Gtk.Box()  # the card inside can be swapped (replaces_id)
        self.card = card(note, handlers)
        self.holder.append(self.card)
        self.presence = Presence(self.holder, origin=(0.0, 0.0), lift=LIFT)
        self.revealer = Gtk.Revealer(child=self.presence, reveal_child=False, transition_duration=REFLOW_MS,
                                     transition_type=Gtk.RevealerTransitionType.SLIDE_DOWN)
        # a Revealer clips to its box, which cut each card's shadow off in a hard
        # rectangle. Unclipped is safe: only the newest opens (at the top, where the
        # window's edge clips it the same), and one closes only once its card has left
        self.revealer.set_overflow(Gtk.Overflow.VISIBLE)
        self.timer = 0
        self.left = 0  # ms still to show (while held by the pointer)
        self.leaving = False

    def replace(self, note, handlers):
        self.note = note
        self.holder.remove(self.card)
        self.card = card(note, handlers)
        self.holder.append(self.card)


class Toasts:
    """handlers: the panel (activate/action/copy_code/dismiss, and expired(note))."""

    def __init__(self, host, handlers):
        self.handlers = handlers
        self.win = layer_window(host, "toasts", keyboard="none", anchors="tl")
        self.win.add_css_class("mars-notifications")  # the panel's CSS styles the toasts too
        set_margin(self.win, "t", WAYBAR_HEIGHT)
        self.stack = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["toasts"],
                             width_request=WIDTH + 8 + SHADOW_PACKED_ROOM[0], valign=Gtk.Align.START)
        self.win.set_child(self.stack)
        self.items: dict[int, Toast] = {}
        self.held = False
        hover = Gtk.EventControllerMotion()
        hover.connect("enter", lambda *_: self.hold(True))
        hover.connect("leave", lambda *_: self.hold(False))
        self.win.add_controller(hover)
        self.win.connect("notify::default-height", lambda *_: self.update_region())

    # ── arriving, replaced, going ──

    def show(self, note, replaced: bool):
        toast = self.items.get(note.id)
        if toast and not toast.leaving:
            toast.replace(note, self.handlers)
            self.arm(toast)
            self.update_region()
            return
        toast = Toast(note, self.handlers)
        self.items[note.id] = toast
        self.stack.prepend(toast.revealer)
        if not self.win.get_visible():
            self.win.present()
        toast.revealer.set_reveal_child(True)
        toast.revealer.connect("notify::child-revealed", lambda *_: self.update_region())
        toast.presence.enter()
        self.arm(toast)
        live = [t for t in self.items.values() if not t.leaving]
        for old in live[:-MAX]:  # oldest first (dict order): beyond MAX, they go to the center
            self.expire(old.note.id)
        GLib.idle_add(self.update_region)

    def remove(self, note_id: int):
        """Take a toast away: out on the shared exit, then the others close up."""
        toast = self.items.get(note_id)
        if toast is None or toast.leaving:
            return
        toast.leaving = True
        self.disarm(toast)

        def gone():
            toast.revealer.set_reveal_child(False)
            GLib.timeout_add(REFLOW_MS + 30, drop)

        def drop():
            if self.items.get(note_id) is toast:
                del self.items[note_id]
            self.stack.remove(toast.revealer)
            if not self.items:
                self.win.set_visible(False)
            else:
                self.update_region()
            return GLib.SOURCE_REMOVE
        if toast.card.going:  # swiped off: it's already out of sight
            gone()
        else:
            toast.presence.leave(gone)

    def clear(self):
        for note_id in list(self.items):
            self.remove(note_id)

    def newest(self) -> int | None:
        live = [i for i, t in self.items.items() if not t.leaving]
        return live[-1] if live else None

    # ── timing ──

    def arm(self, toast: Toast):
        self.disarm(toast)
        toast.left = toast.note.timeout
        if toast.left > 0 and not self.held:
            toast.timer = GLib.timeout_add(toast.left, self.on_timeout, toast.note.id)

    def disarm(self, toast: Toast):
        if toast.timer:
            GLib.source_remove(toast.timer)
            toast.timer = 0

    def on_timeout(self, note_id: int) -> bool:
        toast = self.items.get(note_id)
        if toast:
            toast.timer = 0
            self.expire(note_id)
        return GLib.SOURCE_REMOVE

    def expire(self, note_id: int):
        toast = self.items.get(note_id)
        if toast and not toast.leaving:
            self.remove(note_id)
            self.handlers.expired(toast.note)

    def hold(self, on: bool):
        """The pointer is over the toasts: they wait for it (and get a moment after)."""
        self.held = on
        for toast in self.items.values():
            if toast.leaving or toast.note.timeout <= 0:
                continue
            self.disarm(toast)
            if not on:
                toast.timer = GLib.timeout_add(max(HOLD_AFTER_HOVER, toast.left // 2), self.on_timeout,
                                               toast.note.id)

    # ── where clicks land ──

    def update_region(self) -> bool:
        """Only the cards take clicks; the shadow room around them passes them through."""
        surface = self.win.get_surface()
        if surface is None:
            return GLib.SOURCE_REMOVE
        region = cairo.Region()
        for toast in self.items.values():
            ok, b = toast.card.compute_bounds(self.win)
            if ok and b.size.width > 0 and b.size.height > 0:
                region.union(cairo.RectangleInt(int(b.origin.x), int(b.origin.y),
                                                int(b.size.width) + 1, int(b.size.height) + 1))
        surface.set_input_region(region)
        return GLib.SOURCE_REMOVE
