"""The call card: a call that rings, is being placed, or is on, under the bar's inbox icon.

    (picture)  Judy
               Incoming voice call            ringing: [Decline] [Answer]
               Calling… / Connecting…         yours, not on yet: [Cancel]
               2:13                           on: [Mute] [Hang Up]

It comes in on the shared entrance (Presence) and stays for as long as the call does: it's
the call's only controls, so it has no timeout and no way to put it off. The daemon rings
and carries the sound; this only shows where the call stands (its Call property) and sends
the buttons back.

Its own layer, keyboard-less, so typing never stops for it, and only the card takes
clicks. Built on the first call; between calls it's unmapped and its clock is stopped."""

import time

from gi.repository import GLib, Gtk

from mars_shell.shared.avatar import Avatar
from mars_shell.shared.motion import Presence, press
from mars_shell.shared.rows import box, label
from mars_shell.shared.tokens import SHADOW_PACKED_ROOM
from mars_shell.shared.window import BAR_HEIGHT, GAP, LIFT, clicks_only_on, hang, layer_window, set_margin

WIDTH = 300
GLYPH_MIC = "\U000F036C"
GLYPH_MIC_OFF = "\U000F036D"


def clock(seconds: float) -> str:
    seconds = max(0, int(seconds))
    hours, rest = divmod(seconds, 3600)
    return f"{hours}:{rest // 60:02}:{rest % 60:02}" if hours else f"{rest // 60}:{rest % 60:02}"


class CallCard:
    name = "inbox"  # hang() puts it under the bar icon that opens this panel

    def __init__(self, host):
        self.host = host
        self.service = None   # whose call it is
        self.call = {}
        self.up = False
        self.win = self.presence = None
        self.ticking = 0

    def show(self, service, call: dict) -> None:
        """The service's call as it stands now; an empty one (no id) takes the card away."""
        if not call.get("id"):
            if service is self.service:
                self.leave()
            return
        self.build()
        self.service, self.call = service, call
        self.avatar.set(call.get("name", ""), call.get("picture", ""))
        self.who.set_label(call.get("name", ""))
        state = call.get("state", "")
        ringing, on = state == "ringing", state == "active"
        self.decline.set_visible(ringing)
        self.answer.set_visible(ringing)
        self.mute.set_visible(on)
        self.hang_up.set_visible(not ringing)
        self.hang_up.set_label("Hang Up" if on else "Cancel")
        muted = bool(call.get("muted"))
        self.mute.set_label(GLYPH_MIC_OFF if muted else GLYPH_MIC)
        self.mute.set_tooltip_text("Turn the microphone on" if muted else "Mute the microphone")
        (self.mute.add_css_class if muted else self.mute.remove_css_class)("active")
        for button in (self.decline, self.answer, self.hang_up, self.mute):
            button.set_sensitive(True)
        self.say()
        self.tick(on)
        self.place()
        if not self.up:
            self.up = True
            self.win.present()
            self.presence.enter()

    def say(self) -> bool:
        call = self.call
        kind = "video" if call.get("video") else "voice"
        state = call.get("state", "")
        if state == "ringing":
            text = f"Incoming {kind} call · {self.service.name}"
        elif state == "calling":
            text = "Calling…"
        elif state == "connecting":
            text = "Connecting…"
        else:
            text = clock(time.time() - call.get("since", time.time()))
            if call.get("muted"):
                text += " · muted"
        self.line.set_label(text)
        return GLib.SOURCE_CONTINUE

    def tick(self, on: bool) -> None:
        """The clock runs only while a call is on."""
        if on and not self.ticking:
            self.ticking = GLib.timeout_add_seconds(1, self.say)
        elif not on and self.ticking:
            GLib.source_remove(self.ticking)
            self.ticking = 0

    # ── the card ──

    def build(self) -> None:
        if self.win is not None:
            return
        win = self.win = layer_window(self.host, "inbox-call", keyboard="none", anchors="tr")
        win.add_css_class("mars-inbox")  # the inbox panel's CSS styles it too
        self.card = box(True, "glass", "padded", "packed", "call", width_request=WIDTH)
        top = box(False, "callhead")
        self.avatar = Avatar(44)
        top.append(self.avatar)
        words = box(True, valign=Gtk.Align.CENTER, hexpand=True)
        self.who = label("", "title", ellipsize=3, max_width_chars=1, hexpand=True)
        self.line = label("", "sub", "num", ellipsize=3, max_width_chars=1, hexpand=True)
        words.append(self.who)
        words.append(self.line)
        top.append(words)
        self.card.append(top)

        actions = box(False, "actions", halign=Gtk.Align.END, spacing=6)
        self.mute = Gtk.Button(label=GLYPH_MIC, css_classes=["pill", "large", "glyphed"])
        self.decline = Gtk.Button(label="Decline", css_classes=["pill", "large", "stop"])
        self.answer = Gtk.Button(label="Answer", css_classes=["pill", "large", "go"])
        self.hang_up = Gtk.Button(label="Hang Up", css_classes=["pill", "large", "stop"])
        self.mute.connect("clicked", lambda _b: self.do("Mute", "(b)", (not self.call.get("muted"),), hold=False))
        self.decline.connect("clicked", lambda _b: self.do("HangUp"))
        self.answer.connect("clicked", lambda _b: self.do("Answer"))
        self.hang_up.connect("clicked", lambda _b: self.do("HangUp"))
        for button in (self.mute, self.decline, self.answer, self.hang_up):
            actions.append(press(button))
        self.card.append(actions)

        self.presence = Presence(self.card, origin=(1.0, 0.0), lift=LIFT)
        self.presence.set_properties(valign=Gtk.Align.START, margin_top=GAP)
        side, _top, bottom = SHADOW_PACKED_ROOM  # room for its shadow (hang() sets the side it hangs by)
        root = Gtk.Box(margin_start=side, margin_bottom=bottom)
        root.append(self.presence)
        win.set_child(root)
        for size in ("notify::default-width", "notify::default-height"):
            win.connect(size, lambda *_a: GLib.idle_add(clicks_only_on, self.win, [self.card]))

    def do(self, method: str, signature=None, args=(), hold: bool = True) -> None:
        """A button: tell the daemon; the card follows when the call's state changes. hold:
        the buttons wait for that (answering takes a moment; a second press mustn't hang up)."""
        if self.service is None:
            return
        if hold:
            for button in (self.decline, self.answer, self.hang_up):
                button.set_sensitive(False)
        self.service.call(method, signature, args,
                          failed=lambda _why: self.service and self.show(self.service, self.service.props.get("Call", {})))

    def place(self) -> None:
        hang(self, True, (1.0, 0.0))
        set_margin(self.win, "t", BAR_HEIGHT)
        GLib.idle_add(clicks_only_on, self.win, [self.card])

    def leave(self) -> None:
        if not self.up:
            return
        self.up = False
        self.tick(False)
        self.service, self.call = None, {}

        def gone():
            if not self.up:  # (not back during its exit)
                self.win.set_visible(False)
        self.presence.leave(gone)
