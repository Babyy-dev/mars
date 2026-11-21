"""The call card: a call that rings, is being placed, or is on, under the bar's inbox icon.

    (picture)  Judy
               Incoming voice call            ringing: [Decline] [Answer]
               Calling… / Connecting…         yours, not on yet: [Mute] [Cancel]
               2:13                    on: [Size] [Share] [Camera] [Hand] [React] [Add] [Mute] [Hang up]
               (a group's: the faces of who's on, a raised hand marked)
                                       [👍 ❤️ 😂 😮 😢 🙏 +] or [Add someone to the call…]: the tray

A video call (or one either side turned a camera on in) grows to show their picture, and
yours in its corner (callvideo.py); clicking their picture (or the size button) makes it
bigger and back. Answering a video call turns your camera on, as a phone does; the camera
button turns it off and on again. Sharing your screen (or a window: the desktop's picker
asks which) sends it in your camera's place; stopping brings the camera back if it was on.

It comes in on the shared entrance (Presence) and stays for as long as the call does: it's
the call's only controls, so it has no timeout and no way to put it off. The daemon rings
and carries the sound; this only shows where the call stands (its Call property) and sends
the buttons back.

Its own layer, keyboard-less, so typing never stops for it, and only the card takes
clicks. Built on the first call; between calls it's unmapped and its clock is stopped."""

import time
import zlib

from gi.repository import GLib, Gtk

from mars_shell.shared.avatar import Avatar
from mars_shell.shared.motion import Grow, Presence, Rise, press
from mars_shell.shared.rows import box, label
from mars_shell.shared.tokens import SHADOW_PACKED_ROOM, SLIDE_MS
from mars_shell.shared.window import (BAR_HEIGHT, GAP, LIFT, clicks_only_on, hang, layer_window, set_keyboard,
                                      set_margin)

from .callvideo import THEIRS, CallVideo
from .chats import ChatList
from .look import FACE, GLYPH_REACT
from .chat.reactions import pick_emoji, reaction_row

WIDTH = 300
WIDE = 424             # with video
GLYPH_MIC = "\U000F036C"
GLYPH_MIC_OFF = "\U000F036D"
GLYPH_CAMERA = "\U000F0567"
GLYPH_CAMERA_OFF = "\U000F0568"
GLYPH_SHARE = "\U000F1483"     # a screen, shared
GLYPH_BIGGER = "\U000F0293"
GLYPH_SMALLER = "\U000F0294"
PADDING = WIDE - THEIRS[0]  # the card around its picture
GLYPH_HAND = "\U000F1821"      # a hand, raised (waving)
GLYPH_ADD_PERSON = "\U000F0014"
FACES = 8              # people of a group call shown by face (the rest: "+N")
PICKED = 40            # people offered to add
PICKER_HEIGHT = 230    # px, their list (it scrolls)
FLOAT_FROM, FLOAT_TALL = 12, 56  # px: where a reaction starts over the card's foot; its height (emoji, name)
SEARCH_MS = 180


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
        self.big = False     # their picture made bigger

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
        self.mute.set_visible(not ringing)  # (muted while it rings: told to them as it's answered)
        self.hang_up.set_visible(not ringing)
        self.hang_up.set_label("Hang up" if on else "Cancel")
        camera = bool(call.get("camera"))
        self.camera.set_visible(on)
        self.camera.set_label(GLYPH_CAMERA if camera else GLYPH_CAMERA_OFF)
        self.camera.set_tooltip_text("Turn your camera off" if camera else "Turn your camera on")
        # (marked when off in a video call; off is how a voice call is)
        marked = not camera and bool(call.get("video"))
        (self.camera.add_css_class if marked else self.camera.remove_css_class)("active")
        group = bool(call.get("group"))
        self.hand.set_visible(on and group)
        self.react.set_visible(on and group)
        self.add.set_visible(on)
        hand = bool(call.get("hand"))
        self.hand.set_tooltip_text("Lower your hand" if hand else "Raise your hand")
        (self.hand.add_css_class if hand else self.hand.remove_css_class)("active")
        self.fill_crowd(call)
        if not on:
            self.close_tray()
        sharing = bool(call.get("sharing"))
        self.share.set_visible(on)
        self.share.set_tooltip_text("Stop sharing your screen" if sharing else "Share your screen or a window")
        (self.share.add_css_class if sharing else self.share.remove_css_class)("active")
        moving = bool(call.get("video")) and state in ("active", "connecting", "calling")
        grew = self.video.get_visible() != moving
        self.video.set_visible(moving)
        self.size.set_visible(moving and bool(call.get("their_video")))  # (nothing to enlarge before)
        if not moving:
            self.big = False
        self.resize()
        if grew and self.win is not None:
            # (the clickable area follows the card's new size once it has been laid out)
            self.after_paint(lambda: clicks_only_on(self.win, [self.card]))
        if moving:
            self.video.show(call)
        else:
            self.video.stop()
        muted = bool(call.get("muted"))
        self.mute.set_label(GLYPH_MIC_OFF if muted else GLYPH_MIC)
        self.mute.set_tooltip_text("Turn the microphone on" if muted else "Mute the microphone")
        (self.mute.add_css_class if muted else self.mute.remove_css_class)("active")
        for button in (self.decline, self.answer, self.hang_up, self.mute, self.camera, self.share, self.hand,
                       self.react, self.add):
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
            text = f"Incoming {'group ' if call.get('group') else ''}{kind} call · {self.service.name}"
        elif state == "calling":
            text = "Calling…"
        elif state == "connecting":
            text = "Connecting…"
        else:
            text = clock(time.time() - call.get("since", time.time()))
            if call.get("group"):
                on = 1 + sum(1 for p in call.get("people") or [] if p[2] == "connected")
                text = f"{on} in the call · {text}"
            if call.get("muted"):
                text += " · muted"
        # what's wrong with your camera (the daemon finds out: the camera key, a silent driver)
        note = call.get("camera_note", "")
        if note == "off":
            text += " · camera switched off (Fn+F11)"
        elif note == "silent":
            text += " · your camera isn't giving a picture"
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
        # a group call: who's in it, by face (dimmed: still ringing; a hand: raised)
        self.crowd = box(False, "crowd", spacing=6, visible=False)
        self.card.append(self.crowd)
        self.video = CallVideo(on_resized=self.resized)
        self.video.set_visible(False)
        bigger = Gtk.GestureClick()
        bigger.connect("released", lambda *_a: self.grow(not self.big))
        self.video.add_controller(bigger)
        self.card.append(self.video)

        actions = box(False, "actions", halign=Gtk.Align.END, spacing=6)
        self.camera = Gtk.Button(label=GLYPH_CAMERA_OFF, css_classes=["pill", "large", "glyphed"])
        self.camera.connect("clicked", lambda _b: self.do("Camera", "(b)", (not self.call.get("camera"),), hold=False))
        self.share = Gtk.Button(label=GLYPH_SHARE, css_classes=["pill", "large", "glyphed"])
        self.share.connect("clicked", lambda _b: self.do("ShareScreen", "(b)", (not self.call.get("sharing"),),
                                                          hold=False))
        self.size = Gtk.Button(label=GLYPH_BIGGER, css_classes=["pill", "large", "glyphed"],
                               tooltip_text="Make the picture bigger")
        self.size.connect("clicked", lambda _b: self.grow(not self.big))
        self.mute = Gtk.Button(label=GLYPH_MIC, css_classes=["pill", "large", "glyphed"])
        self.decline = Gtk.Button(label="Decline", css_classes=["pill", "large", "stop"])
        self.answer = Gtk.Button(label="Answer", css_classes=["pill", "large", "go"])
        self.hang_up = Gtk.Button(label="Hang up", css_classes=["pill", "large", "stop"])
        self.mute.connect("clicked", lambda _b: self.do("Mute", "(b)", (not self.call.get("muted"),), hold=False))
        self.decline.connect("clicked", lambda _b: self.do("HangUp"))
        self.answer.connect("clicked", lambda _b: self.do("Answer"))
        self.hang_up.connect("clicked", lambda _b: self.do("HangUp"))
        self.hand = Gtk.Button(label=GLYPH_HAND, css_classes=["pill", "large", "glyphed"])
        self.hand.connect("clicked", lambda _b: self.do("RaiseHand", "(b)", (not self.call.get("hand"),), hold=False))
        self.react = Gtk.Button(label=GLYPH_REACT, css_classes=["pill", "large", "glyphed"],
                                tooltip_text="React for everyone to see")
        self.react.connect("clicked", lambda _b: self.open_tray("reacting"))
        self.add = Gtk.Button(label=GLYPH_ADD_PERSON, css_classes=["pill", "large", "glyphed"],
                              tooltip_text="Add someone to the call")
        self.add.connect("clicked", lambda _b: self.open_tray("adding"))
        for button in (self.size, self.share, self.camera, self.hand, self.react, self.add, self.mute, self.decline,
                       self.answer, self.hang_up):
            actions.append(press(button))
        self.card.append(actions)

        # under the buttons, as asked: the reactions to pick from, or whom to add
        # (it slides open and shut on the GLIDE spring, a Grow; crossfading between the two)
        self.tray = Gtk.Stack(css_classes=["tray"], vhomogeneous=False, transition_duration=SLIDE_MS,
                              transition_type=Gtk.StackTransitionType.CROSSFADE)
        reacting = reaction_row(lambda e: (self.do("CallReact", "(s)", (e,), hold=False), self.close_tray()),
                                self.any_reaction, focusable=False, halign=Gtk.Align.END)
        self.tray.add_named(reacting, "reacting")
        adding = box(True, "adding", spacing=6)
        self.find = Gtk.SearchEntry(css_classes=["search-field"], placeholder_text="Add someone to the call")
        self.find.connect("search-changed", lambda _e: self.ask_people(SEARCH_MS))
        self.find.connect("stop-search", lambda _e: self.close_tray())
        adding.append(self.find)
        self.found = ChatList(self.picked, limit=PICKED)
        adding.append(Gtk.ScrolledWindow(child=self.found, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                         propagate_natural_height=True, max_content_height=PICKER_HEIGHT))
        self.tray.add_named(adding, "adding")
        self.tray_room = Grow(self.tray)
        self.tray_room.set_open(False)
        self.card.append(self.tray_room)
        self.asking = self.ask_timer = 0

        # reactions float up over the card
        self.over = Gtk.Overlay(child=self.card)
        self.presence = Presence(self.over, origin=(1.0, 0.0), lift=LIFT)
        self.presence.set_properties(valign=Gtk.Align.START, margin_top=GAP)
        side, _top, bottom = SHADOW_PACKED_ROOM  # room for its shadow (hang() sets the side it hangs by)
        root = Gtk.Box(margin_start=side, margin_bottom=bottom)
        root.append(self.presence)
        win.set_child(root)
        for size in ("notify::default-width", "notify::default-height"):
            win.connect(size, lambda *_a: GLib.idle_add(clicks_only_on, self.win, [self.card]))

    # ── a group call's ──

    def fill_crowd(self, call: dict) -> None:
        while child := self.crowd.get_first_child():
            self.crowd.remove(child)
        people = list(call.get("people") or [])
        self.crowd.set_visible(bool(call.get("group")) and bool(people))
        for person_id, name, state, hand, *_picture in people[:FACES]:
            face = Avatar(FACE)
            face.set(name, "")
            spot = Gtk.Overlay(child=face, tooltip_text=f"{name} · {'in the call' if state == 'connected' else state or 'invited'}"
                               + (" · hand raised" if hand else ""))
            if state != "connected":
                face.add_css_class("away")
            if hand:
                spot.add_overlay(label(GLYPH_HAND, "badge", "attention", "small", xalign=0.5, halign=Gtk.Align.END,
                                       valign=Gtk.Align.END))
            self.crowd.append(spot)
        if len(people) > FACES:
            self.crowd.append(label(f"+{len(people) - FACES}", "sub", valign=Gtk.Align.CENTER))

    def open_tray(self, which: str) -> None:
        if self.tray_room.open and self.tray.get_visible_child_name() == which:
            return self.close_tray()
        if not self.tray_room.open:
            self.found.clear()  # (the last one's, kept while it folded away)
        self.tray.set_visible_child_name(which)
        self.tray_room.set_open(True)
        if which == "adding":
            set_keyboard(self.win, "on-demand")  # (the search can be typed in: only while it's out)
            self.find.set_text("")
            self.ask_people(0)
            self.find.grab_focus()
        else:
            set_keyboard(self.win, "none")
        self.after_paint(lambda: clicks_only_on(self.win, [self.card]))

    def close_tray(self) -> None:
        if not self.tray_room.open:
            return
        self.tray_room.set_open(False)
        set_keyboard(self.win, "none")
        self.after_paint(lambda: clicks_only_on(self.win, [self.card]))

    def ask_people(self, after_ms: int) -> None:
        """The people to offer, as typed (groups aren't added; those on already aren't)."""
        if self.ask_timer:
            GLib.source_remove(self.ask_timer)

        def ask() -> bool:
            self.ask_timer = 0
            service = self.service
            if service is None:
                return GLib.SOURCE_REMOVE
            self.asking += 1
            asking = self.asking
            on = {p[0] for p in self.call.get("people") or [] if p[2] == "connected"} | {self.call.get("chat", "")}

            def got(rows) -> None:
                if asking == self.asking:
                    self.found.show([dict(row, service=service.name) for row in rows or ()
                                     if not row.get("group") and row.get("id") not in on])
            service.chats(got, limit=PICKED, search=self.find.get_text().strip())
            return GLib.SOURCE_REMOVE
        self.ask_timer = GLib.timeout_add(after_ms, ask) if after_ms else (ask() and 0)

    def any_reaction(self) -> None:
        """The emoji panel, for any emoji to react with."""
        self.close_tray()
        pick_emoji(self.host, lambda e: self.do("CallReact", "(s)", (e,), hold=False))

    def picked(self, chat: dict) -> None:
        self.close_tray()
        self.do("AddToCall", "(s)", (chat["id"],), hold=False)

    def reaction(self, service, who: str, emoji: str) -> None:
        """Someone in the call reacted: their emoji rises over the card and fades."""
        if service is not self.service or not self.up:
            return
        float_up = box(True, "floating")
        float_up.append(label(emoji, "emoji", xalign=0.5))
        float_up.append(label(who.split()[0] if who.split() else who, "sub", xalign=0.5))
        width = max(1, self.card.get_width())
        # (each person rises in a column of their own, the same every time)
        column = 0.15 + 0.6 * ((zlib.crc32(who.encode()) % 100) / 100)
        # (up to the card's top and no further: past it there's nothing to draw on)
        rise = max(24, self.over.get_height() - FLOAT_FROM - FLOAT_TALL)
        self.over.add_overlay(Rise(float_up, rise, then=self.over.remove_overlay, halign=Gtk.Align.START,
                                   valign=Gtk.Align.END, margin_start=int(width * column), margin_bottom=FLOAT_FROM))

    def grow(self, big: bool) -> None:
        """Their picture bigger, or back."""
        if big == self.big or not self.video.get_visible():
            return
        self.big = big
        self.size.set_label(GLYPH_SMALLER if big else GLYPH_BIGGER)
        self.size.set_tooltip_text("Make the picture smaller" if big else "Make the picture bigger")
        self.resize()
        self.after_paint(lambda: clicks_only_on(self.win, [self.card]))

    def resized(self) -> None:
        """Their picture's place changed (it turned tall or wide): the card follows."""
        self.resize()
        self.after_paint(lambda: clicks_only_on(self.win, [self.card]))

    def room(self) -> tuple[int, int] | None:
        """The screen the card is on (px)."""
        surface = self.win.get_surface() if self.win is not None else None
        monitor = surface and self.win.get_display().get_monitor_at_surface(surface)
        if not monitor:
            return None
        area = monitor.get_geometry()
        return area.width, area.height

    def resize(self) -> None:
        if not self.video.get_visible():
            self.card.set_size_request(WIDTH, -1)
            return
        self.card.set_size_request(max(WIDTH, self.video.grow(self.big, self.room()) + PADDING), -1)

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

    def after_paint(self, then) -> None:
        """then() once, after the next frame is painted (laid out at its new size)."""
        clock = self.win.get_frame_clock()
        if clock is None:
            GLib.idle_add(lambda: then() and False)
            return
        handler = None

        def painted(clock):
            clock.disconnect(handler)
            then()
        handler = clock.connect("after-paint", painted)

    def place(self) -> None:
        hang(self, True, (1.0, 0.0))
        set_margin(self.win, "t", BAR_HEIGHT)
        GLib.idle_add(clicks_only_on, self.win, [self.card])

    def leave(self) -> None:
        if not self.up:
            return
        self.up = False
        self.tick(False)
        self.close_tray()
        self.video.stop()
        child = self.over.get_first_child()  # reactions still rising: their clock stops with the card
        while child is not None:
            following = child.get_next_sibling()
            if isinstance(child, Rise):
                self.over.remove_overlay(child)
            child = following
        self.service, self.call = None, {}

        def gone():
            if not self.up:  # (not back during its exit)
                self.win.set_visible(False)
        self.presence.leave(gone)
