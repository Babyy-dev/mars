"""Thread: one conversation, newest at the bottom, and the field to answer in. The same in
the peek panel and the Inbox window.

It asks its service for the last messages when a chat opens, older ones when scrolled to
the top (and of the phone, when the daemon has no more), and adds each new one as the
daemon reports it. It stays at the bottom while you are there, and holds still when you
have scrolled up to read.

While it is being looked at (attend(): its window is the one in use) the daemon is told
which chat is on screen, every so often: it sends no notification for that one, and what
arrives is read as it shows. Told nothing for a while, the daemon notifies again, so a
shell that died can't keep a chat quiet.

GIFs and moving stickers move only while they can be seen (half of one at least), at most
MOVING at once (the ones nearest the end), and only while the conversation is looked at;
one scrolled far out of view lets go of its player. A photo or a video opens in the
viewer (on_view(message)); items(), small() and fetch_for() are what the viewer asks."""

import time

from gi.repository import Gdk, Gio, GLib, Graphene, Gtk, Pango

from mars_shell.shared import menu
from mars_shell.shared.elastic import elastic
from mars_shell.shared.loader import Loader
from mars_shell.shared.motion import Arrive, Glide, Presence, press
from mars_shell.shared.rows import box, label

from .bubble import Bubble
from .compose import Composer
from ..look import DELETE_FOR_S, EDIT_FOR_S, GLYPH_DOWN, GLYPH_PIN, FAILED, PIN_FOR, SENDING, SENT, day_name, day_start
from .players import PLAYERS
from . import msginfo
from .find import FindBar
from .more import About, ForwardPicker
from .reactions import reaction_row

PAGE = 40            # messages asked for at a time
RUN_S = 300          # two from one sender this close together read as one run
NEAR_BOTTOM = 60     # px: within this of the end counts as "at the bottom"
NEAR_TOP = 120       # px: this close to the start, older ones are fetched
LAND_ABOVE = 60       # px: the unread line sits this far below the top when landed on
AWAY = 0.6           # screens up from the end: the way back down is offered
FAR = 3              # screens: a way back longer than this jumps to the last two, then glides
VIEWING_S = 20       # how often the daemon is told the chat is still on screen
FETCHING = 2         # photos fetched at once, as they come into the list
MOVING = 3           # GIFs and stickers moving at once
FAR_PAGES = 2        # this many screens out of view, a GIF lets go of its player


POLL_COUNTS = ("votes", "chosen", "voters")  # what a vote changes in a poll
FLASH_MS = 1400  # how long a message gone to stays lit
SEEK_PAGES = 25  # pages loaded at most to reach one message (~2000 messages)
PINS_WAIT_MS = 400  # a chat that keeps changing (every message) asks for its pins once


def set_only_child(holder: Gtk.Box, widget: Gtk.Widget | None) -> None:
    """`widget` the one thing in `holder` (None: nothing, and holder hidden)."""
    while child := holder.get_first_child():
        holder.remove(child)
    if widget is not None:
        holder.append(widget)
    holder.set_visible(widget is not None)


class Thread(Gtk.Box):
    """open(service, chat) shows a conversation; close() lets its rows go. on_read(service,
    chat): it was looked at (open, and at the bottom). chars: a bubble's width, in characters.
    attach_button=False: no button for the file chooser (a layer that holds the keyboard
    would keep it from the chooser's window); pasting and dropping a file still attach it.
    pick_emoji(then, text=False): the emoji panel, for one emoji (reactions.pick_emoji, given
    the host); None: no "+" by the reactions, no emoji button by the field."""

    def __init__(self, on_read=None, chars: int = 34, attach_button: bool = True, on_about=None, on_open=None,
                 on_view=None, pick_emoji=None, **kw):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, **kw)
        self.pick_emoji = pick_emoji
        self.on_read, self.chars, self.on_about, self.on_open = on_read, chars, on_about, on_open
        self.on_view = on_view
        self.motion_idle = 0
        self.covered = False  # something is over it (the viewer): nothing moves
        self.service = self.chat = None
        self.bubbles: dict[str, Bubble] = {}
        self.first = self.last = None   # the oldest and newest message shown
        self.more = False               # there may be older ones to fetch
        self.asked_phone = False        # the phone has been asked for ones the daemon lacks
        self.loading = False
        self.serial = 0                 # answers for a chat we have since left are dropped
        self.attended = True            # being looked at (attend())
        self.viewing_timer = 0
        self.player = None              # (message id, Gtk.MediaFile): the voice note playing
        self.play_when_here = None      # a message id: play it once it has been fetched
        self.to_fetch: list[str] = []   # photos to fetch by themselves (message ids), in turn
        self.fetching = 0
        self.unfetchable: set[str] = set()  # photos that couldn't come: not asked for again by themselves

        self.list = box(True, "messages", valign=Gtk.Align.END)
        self.scroller = Gtk.ScrolledWindow(child=self.list, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
        self.adj = self.scroller.get_vadjustment()
        self.adj.connect("value-changed", self.on_scrolled)
        self.adj.connect("changed", self.on_grown)  # its length or the room it has changed
        self.stuck = True          # at the bottom: stay there as it grows
        self.land_on = None        # the unread line, to show first once laid out
        self.drafts: dict = {}     # (service, chat) -> what was being written there
        self.on_draft = None       # on_draft((service, chat)): its draft was left there, or taken up
        self.keep_from_end = None  # older ones are being put in above: hold what's in view
        self.settling = False      # moving it ourselves
        self.settle_tick = 0       # a move waiting for the next frame
        wrap = elastic(self.scroller)
        wrap.set_vexpand(True)  # (a plain Gtk.Widget doesn't pass its child's on)
        # "@": something here names you; it goes to where
        self.jump = Gtk.Button(label="@", css_classes=["jump-mention"], halign=Gtk.Align.CENTER,
                               valign=Gtk.Align.END, visible=False, tooltip_text="Where you are mentioned")
        self.jump.connect("clicked", lambda _b: self.jump_to_mention())
        # the way back down: offered once you're a little way up, with how many came since
        self.glide = Glide(self.scroller)
        # a hand on the wheel or the touchpad takes over from a glide
        held = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL,
                                         propagation_phase=Gtk.PropagationPhase.CAPTURE)
        held.connect("scroll-begin", lambda *_: self.glide.stop())
        held.connect("scroll", lambda *_: self.glide.stop() or False)
        self.scroller.add_controller(held)
        down = Gtk.Overlay(child=label(GLYPH_DOWN, "glyph"))
        self.unseen = 0
        self.unseen_count = label("", "count", halign=Gtk.Align.END, valign=Gtk.Align.START, visible=False)
        down.add_overlay(self.unseen_count)
        self.down = Gtk.Button(child=down, css_classes=["to-latest"], tooltip_text="Latest messages")
        self.down.connect("clicked", lambda _b: self.to_latest())
        self.down_presence = Presence(press(self.down), origin=(0.5, 1.0), lift=8, shrink=0.7)
        self.down_presence.set_halign(Gtk.Align.CENTER)
        self.down_presence.set_visible(False)
        self.down_shown = False
        # (bottom middle: where neither side's bubbles keep their time and ticks)
        corner = box(True, "corner", halign=Gtk.Align.CENTER, valign=Gtk.Align.END)
        corner.append(self.jump)
        corner.append(self.down_presence)
        over = Gtk.Overlay(child=wrap, vexpand=True)
        over.add_overlay(corner)
        # what's pinned here: the latest pinned's line; a click goes to it (and then the next)
        self.pins: list[tuple[str, str]] = []
        self.pin_at = 0
        self.pin_bar = box(False, "pinned-bar", visible=False)
        self.pin_bar.append(label(GLYPH_PIN, "glyph", "pinmark"))
        self.pin_line = label("", "line", xalign=0, hexpand=True, ellipsize=Pango.EllipsizeMode.END)
        self.pin_bar.append(self.pin_line)
        self.pin_count = label("", "count-of", "num")
        self.pin_bar.append(self.pin_count)
        self.pin_bar.set_cursor(Gdk.Cursor.new_from_name("pointer"))
        click = Gtk.GestureClick()
        click.connect("released", lambda *_: self.go_to_pin())
        self.pin_bar.add_controller(click)
        self.find = FindBar(on_go=self.go_to_found, on_close=self.close_find)
        self.append(self.find)
        self.seeking = None  # (message id, ts): going to a message older than what's loaded
        self.seek_pages = 0
        self.pins_timer = 0
        self.append(self.pin_bar)
        # what an app puts over the messages (a forum's topics), and under them in the
        # composer's place (a channel you can't write in: its Mute): set_bar(), set_footer()
        self.bar = box(True, "app-bar", visible=False)
        self.append(self.bar)
        self.topic = None  # the forum topic shown (set_topic()); None: all of it
        self.append(over)

        # who is typing, or whether they are there: said here, or by whoever shows the
        # chat's name (on_about)
        self.typing_row = None  # the dots at the end while someone types
        self.about_line = label("", "about", visible=False)
        self.about = About(self.show_about)
        self.append(self.about_line)
        self.forwarding = ForwardPicker()
        self.append(self.forwarding)
        self.composer = Composer(self.send, attach_button=attach_button, on_edit=self.edit,
                                 on_act=self.act, on_typing=self.typing, on_record=self.record,
                                 on_members=self.members, on_poll=self.send_poll,
                                 on_preview=lambda url, then: self.service and self.service.link_preview(url, then),
                                 pick_emoji=pick_emoji)
        self.composer.accept_drops(self)
        self.append(self.composer)
        self.footer = box(True, "app-footer", visible=False)
        self.append(self.footer)
        self.expected: list[dict] = []  # yours, put in at once, their daemon's copies not come yet
        self.sent_count = 0
        self.connect("map", lambda _w: self.want_motion())
        self.connect("unmap", lambda _w: self.motion())  # (now: it is gone already)

    # ── a chat, opened and closed ──

    def open(self, service, chat: dict) -> None:
        self.close()
        self.service, self.chat = service, chat
        self.composer.new_chat()
        draft = self.drafts.pop((service.name, chat["id"]), "")
        if draft:
            self.composer.put_draft(draft)
            if self.on_draft is not None:
                self.on_draft((service.name, chat["id"]))
        self.jump.set_visible(bool(chat.get("mentioned")))
        self.about.reset(bool(chat.get("group")))
        self.serial += 1
        self.stuck = True
        self.loading = True
        self.list.set_opacity(0)
        serial = self.serial
        service.messages(chat["id"], lambda rows: self.on_page(serial, rows, first=True), limit=PAGE)
        self.load_pins()
        self.tell_viewing()

    def attend(self, attended: bool) -> None:
        """Whether anyone is looking (the window is the active one)."""
        if attended == self.attended:
            return
        self.attended = attended
        self.tell_viewing()
        self.want_motion()
        if attended and self.stuck and self.chat is not None:
            self.read()

    def tell_viewing(self) -> bool:
        """Tell the daemon what's on screen, now and for as long as it is."""
        if self.viewing_timer:
            GLib.source_remove(self.viewing_timer)
            self.viewing_timer = 0
        if self.service is None or self.chat is None:
            return GLib.SOURCE_REMOVE
        self.service.viewing(self.chat["id"] if self.attended else "")
        if self.attended:
            self.viewing_timer = GLib.timeout_add_seconds(VIEWING_S, self.tell_viewing)
        return GLib.SOURCE_REMOVE

    def close(self) -> None:
        if self.viewing_timer:
            GLib.source_remove(self.viewing_timer)
            self.viewing_timer = 0
        if self.service is not None and self.chat is not None:
            # what was being written stays with its chat, for when it's opened again
            key = (self.service.name, self.chat["id"])
            draft = self.composer.text()
            had = key in self.drafts
            if draft.strip():
                self.drafts[key] = draft
            else:
                self.drafts.pop(key, None)
            if self.on_draft is not None and (had or draft.strip()):
                self.on_draft(key)
        self.land_on = None
        self.composer.clear()  # (while there is still a chat to take "typing" back from)
        if self.service is not None and self.service.subs:  # (not one that has left the bus)
            self.service.viewing("")
        self.service = self.chat = None
        self.serial += 1
        for bubble in self.bubbles.values():
            bubble.release()
        while child := self.list.get_first_child():
            self.list.remove(child)
        self.typing_row = None
        self.expected = []
        self.set_bar(None)  # (an app's: set again, by the window, for the chat opened next)
        self.set_footer(None)
        self.topic = None
        # what belonged to that chat: a search, a way to a message, its pins
        self.seeking = None
        self.find.set_visible(False)
        self.pins, self.pin_at = [], 0
        self.pin_bar.set_visible(False)
        self.bubbles = {}
        self.to_fetch, self.fetching = [], 0
        self.first = self.last = None
        self.more = self.loading = self.asked_phone = False
        self.forwarding.close()
        self.about.reset()
        self.stop_playing()
        self.play_when_here = None
        self.glide.stop()
        self.show_down(False, animate=False)

    def focus_field(self) -> None:
        self.composer.focus()

    def step_back(self) -> bool:
        """Escape: out of a reply, an edit, a recording or a held file first. False if there was none."""
        if self.find.get_visible():
            self.close_find()
            return True
        return self.forwarding.close() or self.composer.step_back()

    # ── messages ──

    def on_page(self, serial: int, rows: list[dict], first: bool = False) -> None:
        if serial != self.serial:
            return
        self.loading = False
        self.more = len(rows) >= PAGE
        if not self.more and not self.asked_phone and (rows or self.bubbles):
            self.asked_phone = True  # the daemon has no more: the phone may
            self.service.more_history(self.chat["id"])
        if first:
            unread = self.chat.get("unread", 0) if self.chat else 0
            for message in rows:
                self.add(message)
            self.mark_unread_start(rows, unread)
            self.read()
            if not rows:
                self.list.set_opacity(1)  # (nothing to settle: what comes shows at once)
            GLib.idle_add(self.seek_on)
            return
        GLib.idle_add(self.seek_on)
        # older ones go in above what's shown, which mustn't move
        if not self.stuck:
            self.keep_from_end = self.adj.get_upper() - self.adj.get_value()
        anchor = self.list.get_first_child()
        was_first = self.first
        self.first = None
        older = [m for m in rows if m["id"] not in self.bubbles]
        previous = None
        for message in older:
            self.place(message, previous, before=anchor)
            previous = message
        if not older:
            self.more = False  # only ones we had: that was the start of what the daemon holds
        if older:
            self.first = older[0]
            # the day line the old top carried is now doubled if the page ends on its day
            if was_first and day_start(was_first["ts"]) == day_start(older[-1]["ts"]) and anchor is not None \
                    and anchor.has_css_class("day"):
                self.list.remove(anchor)
        else:
            self.first = was_first

    def mark_unread_start(self, rows: list[dict], unread: int) -> None:
        """A line over the first message not read yet ("3 unread messages"), as the chat
        opens; landed on instead of the end when what's unread is more than fits."""
        theirs = [m for m in rows if not m["me"] and m.get("kind") != "notice"]
        if unread <= 0 or not theirs:
            return
        start = theirs[-min(unread, len(theirs))]
        bubble = self.bubbles.get(start["id"])
        if bubble is None:
            return
        bubble = self.shown_as(bubble)
        count = min(unread, len(theirs))
        line = label(f"{count} unread message{'s' if count != 1 else ''}", "unread-line", xalign=0.5)
        self.list.insert_child_after(line, bubble.widget.get_prev_sibling())
        self.land_on = line

    def place(self, message: dict, previous: dict | None, before=None, arrive: bool = False) -> None:
        """Build the message's bubble (and a day line when it starts a day), put before `before`
        (None: at the end). arrive: it just came (or you just sent it), while the conversation
        is looked at: it grows out of its tail's corner (Arrive) instead of appearing."""
        def put(widget):
            if before is None and self.typing_row is not None:  # (the dots stay last)
                self.list.insert_child_after(widget, self.typing_row.get_prev_sibling())
            elif before is None:
                self.list.append(widget)
            else:
                self.list.insert_child_after(widget, before.get_prev_sibling())  # (after None: first)
        new_day = previous is None or day_start(previous["ts"]) != day_start(message["ts"])
        if new_day:
            put(label(day_name(message["ts"]), "day", xalign=0.5))
        run = (not new_day and previous is not None and previous["me"] == message["me"]
               and previous.get("sender") == message.get("sender") and message["ts"] - previous["ts"] < RUN_S)
        bubble = self.bubble(message, run)
        self.bubbles[message["id"]] = bubble
        # a photo of the album the one before began: drawn in that one's grid, no bubble of its own
        head = self.album_head(previous, message) if run else None
        if head is not None and bubble.groups():
            head.join(bubble)
            self.want(bubble)
            if bubble.can_move():
                self.want_motion()
            return
        if bubble.can_move():
            self.want_motion()
        shown = self.in_topic(message)
        if not shown:
            bubble.widget.set_visible(False)
        if arrive and shown and self.get_mapped():
            bubble.widget = Arrive(bubble.widget, bubble.holder, end=message["me"])  # (the list's child from now on)
        put(bubble.widget)
        self.want(bubble)

    def album_head(self, previous: dict | None, message: dict) -> Bubble | None:
        """The bubble an album's photo is drawn in, if `message` goes on the album `previous`
        is a photo of (the same sender's, in a row)."""
        album = message.get("album")
        if not album or previous is None or previous.get("album") != album:
            return None
        before = self.bubbles.get(previous["id"])
        if before is None or not before.groups():
            return None
        return before.head or before

    def dissolve(self, bubble: Bubble) -> list[Bubble]:
        """The album `bubble` is drawn in, undone: each photo in a row of its own, in order
        (it's about to change, or go); the album's bubbles, or [] for a bubble in none."""
        head = bubble.head or (bubble if bubble.members else None)
        if head is None:
            return []
        rest = head.scatter()
        after = head.widget
        for member in rest:
            self.list.insert_child_after(member.widget, after)
            member.widget.set_visible(after.get_visible())
            after = member.widget
        return [head, *rest]

    def regroup(self, bubbles: list[Bubble]) -> None:
        """An album's photos (each in its own row, in order) drawn together again: each run of
        ones that can be (Bubble.groups) in its first one's grid."""
        head = None
        for bubble in bubbles:
            if not bubble.groups():
                head = None
            elif head is None:
                head = bubble
            else:
                if bubble.widget.get_parent() is self.list:
                    self.list.remove(bubble.widget)
                head.join(bubble)

    def shown_as(self, bubble: Bubble) -> Bubble:
        """The bubble that's in the list for `bubble`: the album's it's drawn in, or itself."""
        return bubble.head or bubble

    def want(self, bubble: Bubble) -> None:
        """A photo not here yet is fetched by itself, a few at a time, as WhatsApp does."""
        known = bubble.message["id"]
        if bubble.needs_fetching() and known not in self.to_fetch and known not in self.unfetchable:
            self.to_fetch.append(bubble.message["id"])
            self.fetch_next()

    def fetch_next(self) -> None:
        while self.fetching < FETCHING and self.to_fetch:
            bubble = self.bubbles.get(self.to_fetch.pop())  # (the newest first: nearest the bottom)
            if bubble is not None and bubble.needs_fetching():
                self.fetching += 1
                self.fetch_media(bubble, quiet=True)

    def bubble(self, message: dict, run: bool) -> Bubble:
        return Bubble(message, bool(self.chat and self.chat.get("group")), run, self.chars, self.fetch_media,
                      on_reply=lambda bubble: self.composer.reply_to(bubble.message),
                      on_react=self.reactions_for, on_menu=self.menu_for, on_play=self.play,
                      on_mention=self.open_mentioned, on_view=self.view, on_vote=self.vote, on_press=self.press,
                      on_reacted=lambda bubble, emoji: self.react(bubble.message["id"], emoji))

    def add(self, message: dict, arrive: bool = False) -> None:
        """A message at the end: one the page brought, or a new one (arrive: it just came)."""
        known = self.bubbles.get(message["id"])
        if known is not None:
            self.redo(known, message)
            return
        self.place(message, self.last, arrive=arrive)
        self.last = message
        if self.first is None:
            self.first = message

    def on_message(self, service, chat_id: str, message: dict) -> None:
        """The daemon's Message signal."""
        if service is not self.service or self.chat is None or chat_id != self.chat["id"]:
            return
        new = message["id"] not in self.bubbles
        mine = self.sent_copy(message) if new else None
        if mine is not None:
            return self.came(mine, message)
        self.add(message, arrive=new)
        if new and not message["me"]:
            self.chat["unread"] = self.chat.get("unread", 0) + 1
            if message.get("for_you") and not self.stuck:
                self.jump.set_visible(True)
            if not self.stuck:
                self.unseen += 1
                self.unseen_count.set_label(str(self.unseen) if self.unseen < 100 else "99+")
                self.unseen_count.set_visible(True)
            self.about.said(message.get("name", ""))
        if self.stuck:
            self.read()

    def redo(self, old: Bubble, message: dict) -> None:
        """The same message again, changed (edited, or its photo has been fetched): a new
        bubble in the old one's place."""
        if message == old.message:
            return
        if old.poll is not None and message.get("options") == old.message.get("options") \
                and {k: v for k, v in message.items() if k not in POLL_COUNTS} \
                == {k: v for k, v in old.message.items() if k not in POLL_COUNTS}:
            # only the counts changed: the same poll, its bars gliding to them
            old.message = message
            old.poll.show(message)
            for known in (self.first, self.last):
                if known is not None and known["id"] == message["id"]:
                    known.update(message)
            return
        album = self.dissolve(old)  # (an album's photo: each in its own row till it's done)
        new = self.bubble(message, old.run)
        old.release()
        self.bubbles[message["id"]] = new
        if isinstance(old.widget, Arrive):  # (arriving still, maybe: it goes on, the new one in it)
            old.widget.replace(new.widget, new.holder)
            new.widget = old.widget
        else:
            new.widget.set_visible(old.widget.get_visible())  # (in the topic shown, or not)
            self.list.insert_child_after(new.widget, old.widget)
            self.list.remove(old.widget)
        if album:
            self.regroup([new if b is old else b for b in album])
        self.want(new)
        if new.can_move():
            self.want_motion()
        for known in (self.first, self.last):
            if known is not None and known["id"] == message["id"]:
                known.update(message)

    def on_deleted(self, service, chat_id: str, message_id: str) -> None:
        bubble = self.bubbles.get(message_id)
        if service is self.service and self.chat is not None and chat_id == self.chat["id"] and bubble:
            if self.player is not None and self.player[0] == message_id:
                self.stop_playing()
            album = self.dissolve(bubble)
            bubble.release()
            del self.bubbles[message_id]
            self.list.remove(bubble.widget)
            if album:  # (the rest of its album, together again)
                self.regroup([b for b in album if b is not bubble])

    def on_history(self, service, chat_id: str) -> None:
        """Older messages reached the daemon: the ones before what's shown can be asked for."""
        if service is not self.service or self.chat is None or chat_id not in ("", self.chat["id"]):
            return
        self.more = True
        self.asked_phone = False
        if not self.bubbles:
            self.open(service, self.chat)
        else:
            self.load_older()

    def on_status(self, service, chat_id: str, message_id: str, status: int) -> None:
        bubble = self.bubbles.get(message_id)
        if service is self.service and self.chat is not None and chat_id == self.chat["id"] and bubble:
            bubble.set_status(status)

    def read(self) -> None:
        if self.attended and self.on_read and self.service is not None and self.chat.get("unread"):
            self.chat["unread"] = 0
            self.on_read(self.service, self.chat)

    def fetch_media(self, bubble: Bubble, quiet: bool = False, then=None) -> None:
        """A photo or a file not fetched yet: ask the daemon for it, and show (or open) it
        when it has come. quiet: fetched by itself, not asked for; nothing said if it fails.
        then(path, or None if it couldn't come): instead of opening it (the viewer's)."""
        if self.service is None:
            return
        serial, message = self.serial, bubble.message
        picture = message.get("kind") in ("image", "sticker", "video")
        if not quiet:
            bubble.stamp.set_label("Fetching…")  # (its time is back when it's here, or couldn't come)
            bubble.show_progress(0.0)

        def settled() -> None:
            if quiet and serial == self.serial:
                self.fetching -= 1
                self.fetch_next()

        def got(path):
            settled()
            if then is not None:
                then(path)
            if serial != self.serial or message["id"] not in self.bubbles:
                return
            # (the daemon announces the message again once it has its file: that may have
            # made its bubble anew already)
            current = self.bubbles[message["id"]]
            if current is bubble:
                bubble.set_status(message.get("status", SENT))
            if path and (picture or bubble.play_button is not None):
                if current is bubble:
                    self.redo(bubble, dict(message, media=path))  # (the bubble again, around what it now has)
                if self.play_when_here == message["id"]:
                    self.play_when_here = None
                    self.play(self.bubbles[message["id"]])
            elif path and not quiet and then is None:
                Gtk.FileLauncher.new(Gio.File.new_for_path(path)).launch(None, None, None)

        def failed(why: str) -> None:
            settled()
            if then is not None:
                then(None)
            if self.bubbles.get(message["id"]) is bubble:
                bubble.show_progress(None)
            if quiet:
                self.unfetchable.add(message["id"])
                return
            if serial == self.serial and self.bubbles.get(message["id"]) is bubble:
                bubble.set_status(message.get("status", SENT))
                bubble.bubble.set_tooltip_text(f"Couldn't fetch it: {why}")
                self.composer.say("Couldn't fetch it")
        self.service.media(self.chat["id"], message["id"], got, failed, asked=not quiet)

    # ── voice notes and songs, played in place ──

    def stop_playing(self) -> None:
        if self.player is None:
            return
        message_id, media = self.player
        self.player = None
        PLAYERS.give(media)
        bubble = self.bubbles.get(message_id)
        if bubble is not None:
            bubble.show_playing(False)

    def play(self, bubble: Bubble) -> None:
        """The bubble's button: play it (fetching it first if it isn't here), or pause it."""
        message = bubble.message
        if self.player is not None and self.player[0] == message["id"]:
            media = self.player[1]
            media.set_playing(not media.get_playing())
            return
        self.stop_playing()
        if not message.get("media"):
            self.play_when_here = message["id"]
            self.fetch_media(bubble)
            return
        self.player = (message["id"], None)

        def moved(media, _pspec=None):
            if self.player is None or self.player[1] is not media:
                return
            shown = self.bubbles.get(message["id"])
            if media.get_ended() or media.get_error() is not None:
                self.stop_playing()
            elif shown is not None:
                shown.show_playing(media.get_playing(), media.get_timestamp() / 1e6, media.get_duration() / 1e6)
        media = PLAYERS.take(message["media"], notify_timestamp=moved, notify_playing=moved, notify_ended=moved,
                             notify_duration=moved, notify_error=moved)
        self.player = (message["id"], media)
        media.play()
        if message.get("kind") == "voice" and not message.get("me") and self.service is not None:
            self.service.played(self.chat["id"], message["id"])  # (their blue microphone)

    # ── scrolling ──

    def on_scrolled(self, adj) -> None:
        if self.settling:  # our own move, not a look elsewhere
            return
        from_end = adj.get_upper() - adj.get_page_size() - adj.get_value()
        self.stuck = from_end <= NEAR_BOTTOM
        if self.stuck and self.chat is not None:
            self.read()
        if self.chat is not None and not self.loading and not self.glide.running:
            self.show_down(from_end > adj.get_page_size() * AWAY or (self.down_shown and not self.stuck))
        self.load_older()
        self.want_motion()

    def load_older(self) -> None:
        """Near the top with more to show: the page before the oldest message here."""
        if self.adj.get_value() < NEAR_TOP and self.more and not self.loading and self.first is not None \
                and self.service is not None:
            self.loading = True
            serial = self.serial
            self.service.messages(self.chat["id"], lambda rows: self.on_page(serial, rows),
                                  before=self.first["ts"], limit=PAGE)

    def on_grown(self, _adj) -> None:
        """Its length, or the room it has, changed. That is announced from inside the
        viewport's own layout, where a move would be lost (the layout it asks for is
        dropped as the running one ends): so move on the next frame, before its layout."""
        if not self.settle_tick:
            self.settle_tick = self.add_tick_callback(self.settle)

    def settle(self, _widget=None, _clock=None) -> bool:
        """At the bottom it stays there, whatever was added and wherever; scrolled up,
        what's in view holds still while older ones go in above it."""
        self.settle_tick = 0
        adj = self.adj
        if self.land_on is not None:
            ok, at = self.land_on.compute_point(self.list, Graphene.Point())
            if ok and adj.get_upper() > adj.get_page_size():
                target = at.y - LAND_ABOVE
                if target < adj.get_upper() - adj.get_page_size() - NEAR_BOTTOM:
                    self.stuck = False  # (more unread than fits: the first of it, not the end)
                    self.move(max(0.0, target))
                self.land_on = None
        if self.stuck:
            self.keep_from_end = None
            self.move(adj.get_upper() - adj.get_page_size())
        elif self.keep_from_end is not None:
            target = adj.get_upper() - self.keep_from_end
            if target > adj.get_value():  # (the older ones are in)
                self.keep_from_end = None
                self.move(target)
        if self.bubbles:
            self.list.set_opacity(1)  # (clear until the first page is where it belongs)
        self.want_motion()
        return GLib.SOURCE_REMOVE

    def move(self, value: float) -> None:
        self.settling = True
        self.adj.set_value(value)
        self.settling = False

    def show_down(self, shown: bool, animate: bool = True) -> None:
        """The way back down: in (rising and growing out of the corner) or away."""
        if not shown:
            self.unseen = 0
            self.unseen_count.set_visible(False)
        if shown == self.down_shown:
            return
        self.down_shown = shown
        presence = self.down_presence
        if shown:
            presence.set_visible(True)
            presence.enter()
            if not animate:
                presence.settle()
        elif animate and presence.get_mapped():
            presence.leave(then=lambda: presence.set_visible(self.down_shown))
        else:
            presence.set_visible(False)

    def to_latest(self) -> None:
        """Back to the newest message on a glide; from far up, the last two screens of it."""
        adj = self.adj
        end = adj.get_upper() - adj.get_page_size()
        if end - adj.get_value() > adj.get_page_size() * FAR:
            self.glide.stop()
            self.move(end - adj.get_page_size() * 2)
        self.glide.to(end)
        self.show_down(False)

    # ── what moves (GIFs, moving stickers) ──

    def want_motion(self) -> None:
        """Something that decides what may move changed: decided once, when idle."""
        if not self.motion_idle:
            self.motion_idle = GLib.idle_add(self.motion)

    def motion(self) -> bool:
        self.motion_idle = 0
        movers = [b for b in self.bubbles.values() if b.can_move()]
        if not movers:
            return GLib.SOURCE_REMOVE
        looked_at = self.attended and not self.covered and self.get_mapped() and self.chat is not None
        top = self.adj.get_value()
        page = self.adj.get_page_size()
        bottom = top + page
        seen = []
        origin = Graphene.Point()
        for bubble in movers:
            ok, at = bubble.picture.compute_point(self.list, origin)
            height = bubble.picture.get_height()
            if not ok or height <= 0:
                continue
            y0, y1 = at.y, at.y + height
            if looked_at and min(y1, bottom) - max(y0, top) >= height / 2:
                seen.append((y1, bubble))
            elif y1 < top - FAR_PAGES * page or y0 > bottom + FAR_PAGES * page:
                bubble.release()
        seen.sort(key=lambda pair: pair[0], reverse=True)
        moving = {id(bubble) for _y, bubble in seen[:MOVING]}
        for bubble in movers:
            bubble.move(id(bubble) in moving)
        return GLib.SOURCE_REMOVE

    # ── the viewer's ──

    def view(self, bubble: Bubble) -> None:
        if self.on_view is not None:
            self.on_view(bubble.message)
        else:
            self.fetch_media(bubble)

    def items(self) -> list[dict]:
        """The photos and videos here (GIFs too), oldest first."""
        found = [b.message for b in self.bubbles.values() if b.message.get("kind") in ("image", "video")]
        return sorted(found, key=lambda m: m.get("ts", 0))

    def small(self, message_id: str):
        """The picture of it already in the conversation (a stand-in, in the viewer)."""
        bubble = self.bubbles.get(message_id)
        return bubble.photo.texture if bubble is not None and bubble.photo is not None else None

    def in_sight(self, message_id: str):
        """Its picture in the conversation, if it is wholly in sight (the viewer grows out
        of it and goes back into it)."""
        bubble = self.bubbles.get(message_id)
        photo = bubble.photo if bubble is not None else None
        if photo is None or not photo.get_mapped():
            return None
        ok, b = photo.compute_bounds(self.scroller)
        if not ok or b.origin.y < 0 or b.origin.y + b.size.height > self.scroller.get_height():
            return None
        return photo

    def reveal(self, message_id: str) -> None:
        """Brought into the middle of sight (the viewer's Show in chat)."""
        bubble = self.bubbles.get(message_id)
        if bubble is None:
            return
        bubble = self.shown_as(bubble)
        ok, at = bubble.widget.compute_point(self.list, Graphene.Point())
        if not ok:
            return
        page = self.adj.get_page_size()
        aim = at.y + bubble.widget.get_height() / 2 - page / 2
        self.stuck = False
        self.move(max(0.0, min(self.adj.get_upper() - page, aim)))

    def fetch_for(self, message: dict, then) -> None:
        bubble = self.bubbles.get(message["id"])
        if bubble is None:
            return then(None)
        self.fetch_media(bubble, then=then)

    def stream_for(self, message: dict, then) -> None:
        if self.service is None:
            return then(None)
        self.service.stream(self.chat["id"], message["id"], then, failed=lambda _why: then(None))

    def on_progress(self, service, chat_id: str, message_id: str, done: int, total: int) -> None:
        """The daemon's Progress signal."""
        bubble = self.bubbles.get(message_id)
        if service is self.service and self.chat is not None and chat_id == self.chat["id"] and bubble \
                and bubble.fetched is not None and bubble.fetched.get_visible() and total > 0:
            bubble.show_progress(min(1.0, done / total))

    # ── answering (the composer's on_send; a message's reactions and menu) ──

    def send(self, text: str, path: str | None, reply: str, preview: bool = True) -> None:
        if self.service is None:
            return
        service, chat_id, composer = self.service, self.chat["id"], self.composer
        self.stuck = True

        def here() -> bool:
            return self.service is service and self.chat is not None and self.chat["id"] == chat_id

        def failed(why: str) -> None:
            if here():  # back in the field, so nothing typed (or picked) is lost
                composer.restore(text, path)
                composer.say(f"Not sent: {why}")
        if path is not None:
            composer.say("Sending…")
            service.send_file(chat_id, path, text, then=lambda _id: here() and composer.say(None), failed=failed)
        elif self.loading and not self.bubbles:  # (the chat's first page isn't here: it would go above it)
            service.send(chat_id, text, failed=failed, reply_to=reply, preview=preview)
        else:
            mine = self.expect(text, reply)

            def not_sent(why: str) -> None:
                if here():
                    # back in the field; or, something new typed there already, kept here, marked
                    self.unexpect(mine, keep=bool(composer.text() or composer.attachment))
                failed(why)

            def sent(message_id: str) -> None:  # (its copy has mostly come already, as a Message)
                if here():
                    self.sent_as(mine, message_id)
            service.send(chat_id, text, then=sent, failed=not_sent, reply_to=reply, preview=preview)

    def expect(self, text: str, reply: str) -> dict:
        """Your message, in the list at once, growing out of its tail's corner, a
        clock for its ticks; the daemon's own copy takes its place once it's sent (came())."""
        self.sent_count += 1
        quoted = self.bubbles[reply].message.get("text", "") if reply in self.bubbles else ""
        shown = self.composer.as_read(text)  # (names, as the daemon's copy will say them)
        mine = {"id": f"sending-{self.sent_count}", "sender": "", "name": "", "me": True, "ts": int(time.time()),
                "kind": "text", "text": shown, "mentions": self.composer.named(shown), "status": SENDING,
                "quoted": quoted, "as_sent": text, "reply": reply}
        self.add(mine, arrive=True)
        self.expected.append(mine)  # (after: it isn't its own copy)
        return mine

    def sent_copy(self, message: dict) -> dict | None:
        """Which of yours put in at send (expect()) the daemon's new `message` is, if one is:
        the one the daemon already said it's called; else the oldest with its words, as read
        or as sent ("@Alice" goes as her number; one not in your contacts is "@~ Alice")."""
        if not message["me"]:
            return None
        named = next((m for m in self.expected if m.get("sent_id") == message["id"]), None)
        if named is not None:
            return named
        words = message.get("text", "").replace("@~ ", "@")
        return next((m for m in self.expected if words in (m["text"], m["as_sent"])), None)

    def came(self, mine: dict, message: dict) -> None:
        """The daemon's copy of a message put in at send: it takes that one's place (a new
        bubble in the old one's Arrive, still flying maybe; one that can be answered)."""
        self.expected = [m for m in self.expected if m is not mine]
        bubble = self.bubbles.pop(mine["id"], None)
        mine["id"] = message["id"]  # (self.last may be this same one)
        if bubble is not None:
            self.bubbles[message["id"]] = bubble
            self.redo(bubble, message)

    def sent_as(self, mine: dict, message_id: str) -> None:
        """The daemon said what a message put in at send is called. Its copy came already
        with words that didn't match (changed on the way): that one stays, this one goes.
        It's still to come: it's known by that name when it does."""
        if not any(m is mine for m in self.expected):
            return
        if message_id in self.bubbles:
            self.unexpect(mine)
        else:
            mine["sent_id"] = message_id

    def unexpect(self, mine: dict, keep: bool = False) -> None:
        """A message put in at send that couldn't be sent: out again (it's back in the field),
        or kept, marked as not sent (keep: the field has something new in it)."""
        if not any(m is mine for m in self.expected):  # (its copy came: it's that one now)
            return
        self.expected = [m for m in self.expected if m is not mine]
        if keep:
            bubble = self.bubbles.get(mine["id"])
            if bubble is not None:
                bubble.set_status(FAILED)
            return
        self.take_out(mine)

    def take_out(self, mine: dict) -> None:
        """Yours that wasn't sent, out of the list (and its day's line, if it was all of that
        day); what's last is what was before it."""
        bubble = self.bubbles.pop(mine["id"], None)
        before = None
        if bubble is not None:
            shown = {b.widget: b for b in self.bubbles.values() if b.head is None}
            w = bubble.widget.get_prev_sibling()
            while w is not None and w not in shown:
                w = w.get_prev_sibling()
            before = shown[w] if w is not None else None
            if before is not None and before.members:  # (an album: its last photo is what's last)
                before = before.members[-1]
            before = before.message if before is not None else None
            day = bubble.widget.get_prev_sibling()
            after = bubble.widget.get_next_sibling()
            if day is not None and day.has_css_class("day") and (after is None or after is self.typing_row):
                self.list.remove(day)  # (the day it started: nothing in it now)
            bubble.release()
            self.list.remove(bubble.widget)
        if self.last is mine:
            self.last = before
        if self.first is mine:
            self.first = None

    # ── mentions ──

    def members(self, then) -> None:
        """Whom a message here can mention, for the composer to offer as "@" is typed: a
        group's members (and everyone at once), or the person of the chat."""
        if self.service is None:
            return then([])
        service, chat_id, group = self.service, self.chat["id"], bool(self.chat.get("group"))

        def got(rows) -> None:
            if self.service is service and self.chat is not None and self.chat["id"] == chat_id:
                then(([("all", "Everyone")] if group else []) + rows)
        service.members(chat_id, got, failed=lambda _why: got([]))

    def open_mentioned(self, chat_id: str, name: str) -> None:
        """A name in a message was clicked: their chat (or the group's), here or new."""
        if self.service is None or self.on_open is None:
            return
        service = self.service

        def got(chat) -> None:
            chat = dict(chat) if chat else {"id": chat_id, "name": name, "group": chat_id.endswith("@g.us")}
            self.on_open(dict(chat, service=service.name))
        service.chat(chat_id, got)

    def jump_to_mention(self, tries: int = 8) -> None:
        """To the newest message that names you, older pages fetched until one is here."""
        mine = [b for b in self.bubbles.values() if b.message.get("for_you")]
        if mine:
            self.jump.set_visible(False)
            newest = self.shown_as(max(mine, key=lambda b: b.message.get("ts", 0)))
            ok, at = newest.widget.compute_point(self.list, Graphene.Point())
            if ok:
                self.stuck = False
                self.move(max(0.0, at.y - 80))
            return
        if not self.more or tries <= 0:
            self.jump.set_visible(False)
            return
        self.stuck = False
        self.move(0)
        self.load_older()
        GLib.timeout_add(450, lambda: self.jump_to_mention(tries - 1) and False)

    def send_poll(self, question: str, options: list[str], selectable: int) -> None:
        if self.service is None or self.chat is None:
            return
        self.service.send_poll(self.chat["id"], question, options, selectable,
                               failed=lambda why: self.complain(f"Couldn't send the poll: {why}"))

    # ── finding a message ──

    def open_find(self) -> None:
        if self.service is not None and self.chat is not None:
            self.find.open(self.service, self.chat["id"])

    def close_find(self) -> None:
        self.find.set_visible(False)
        self.composer.focus()

    def go_to_found(self, message: dict) -> None:
        self.close_find()
        self.seek(message["id"], message.get("ts", 0))

    def seek(self, message_id: str, ts: int) -> None:
        """To a message: brought into sight and lit up a moment; one older than what's
        loaded is loaded first, a page at a time (up to SEEK_PAGES; never past its time,
        when it's known)."""
        self.seeking = (message_id, ts)
        self.seek_pages = 0
        self.seek_on()

    def seek_on(self) -> bool:
        if self.seeking is None:
            return GLib.SOURCE_REMOVE
        message_id, ts = self.seeking
        if self.loading and not self.bubbles:
            return GLib.SOURCE_REMOVE  # (the chat's first page is on its way: on_page comes back here)
        if message_id in self.bubbles:
            self.seeking = None
            # (after the layout has placed what just came)
            GLib.timeout_add(60, lambda: (self.reveal(message_id), self.flash(message_id)) and False)
        elif ts and self.first is not None and self.first["ts"] < ts:
            self.seeking = None  # (loaded back past its time: it isn't here)
            self.complain("That message isn't kept here any more")
        elif self.seek_pages >= SEEK_PAGES:
            self.seeking = None
            self.complain("That message is further back than this goes")
        elif self.more and not self.loading and self.first is not None and self.service is not None:
            self.seek_pages += 1
            self.loading = True
            serial = self.serial
            self.service.messages(self.chat["id"], lambda rows: self.on_page(serial, rows),
                                  before=self.first["ts"], limit=PAGE)
        elif not self.more:
            self.seeking = None
            self.complain("That message isn't kept here any more")
        return GLib.SOURCE_REMOVE

    def flash(self, message_id: str) -> None:
        bubble = self.bubbles.get(message_id)
        if bubble is None:
            return
        bubble = self.shown_as(bubble)
        bubble.bubble.add_css_class("found")
        GLib.timeout_add(FLASH_MS, lambda: bubble.bubble.remove_css_class("found") and False)

    # ── pinned messages ──

    def load_pins(self) -> None:
        """What's pinned in the chat, asked again (it opened, or changed)."""
        if self.service is None or self.chat is None:
            return
        serial = self.serial

        def got(pins) -> None:
            if serial != self.serial:
                return
            self.pins = [tuple(p) for p in pins or []]
            self.pin_at = min(self.pin_at, max(0, len(self.pins) - 1))
            self.show_pin()
        self.service.pins(self.chat["id"], got)

    def show_pin(self) -> None:
        self.pin_bar.set_visible(bool(self.pins))
        if not self.pins:
            return
        _id, line = self.pins[self.pin_at]
        self.pin_line.set_label(line or "A message")
        self.pin_count.set_label(f"{self.pin_at + 1} of {len(self.pins)}" if len(self.pins) > 1 else "")

    def go_to_pin(self) -> None:
        """To the pinned message shown; the bar then shows the next one."""
        if not self.pins:
            return
        message_id = self.pins[self.pin_at][0]
        self.seek(message_id, 0)
        self.pin_at = (self.pin_at + 1) % len(self.pins)
        self.show_pin()

    def pin(self, message: dict, seconds: int) -> None:
        if self.service is None or self.chat is None:
            return
        self.service.pin_message(self.chat["id"], message["id"], seconds,
                                 failed=lambda why: self.complain(f"Couldn't: {why}"))

    def on_chat_changed(self, service, chat: dict) -> None:
        if service is self.service and self.chat is not None and chat.get("id") == self.chat["id"]:
            if self.pins_timer:
                GLib.source_remove(self.pins_timer)

            def again() -> bool:
                self.pins_timer = 0
                self.load_pins()
                return GLib.SOURCE_REMOVE
            self.pins_timer = GLib.timeout_add(PINS_WAIT_MS, again)

    def vote(self, bubble: Bubble, names: list[str]) -> None:
        """A choice in a poll (shown already: PollView.choose), sent; if it can't be, the
        poll goes back to how it stood."""
        if self.service is None or self.chat is None:
            return
        message = dict(bubble.message)

        def failed(why: str) -> None:
            current = self.bubbles.get(message["id"])
            if current is not None and current.poll is not None:
                current.poll.show(current.message)
            self.complain(f"Couldn't vote: {why}")
        self.service.vote(self.chat["id"], message["id"], names, failed=failed)

    def react(self, message_id: str, emoji: str) -> None:
        if self.service is not None:
            self.service.react(self.chat["id"], message_id, emoji, failed=self.complain)

    def menu_for(self, bubble) -> list:
        """A message's menu (a right click on it, or its ⋯; reactions_for() goes over it):
        answer it; copy it, send it on, change it (yours, for a quarter of an hour), star it,
        pin it, about it; delete it. A call's line is ours alone: there's only deleting it.
        Yours still sending is nothing anywhere yet: only copying it; one that couldn't be
        sent, sending it again or deleting it (it's nowhere else: no asking)."""
        message = bubble.message
        if message["id"].startswith("sending-"):
            copy = ("Copy", lambda: (self.get_clipboard().set(message["text"]), self.composer.say("Copied")))
            if message.get("status") != FAILED:
                return [copy]
            out = lambda: self.take_out(message)  # noqa: E731
            return [("Send again", lambda: (out(), self.send(message["as_sent"], None, message["reply"]))),
                    copy, None, ("Delete", out, "danger")]
        age = time.time() - message.get("ts", 0)
        local = message["id"].startswith("call-")  # (nothing WhatsApp knows of)
        deleted = message.get("kind") == "deleted"  # (for everyone: only our own copy is left)
        known = not local and not deleted
        text = message.get("kind", "text") == "text"
        answer, act, delete = [], [], []
        if known:
            answer.append(("Reply", lambda: self.composer.reply_to(message)))
        if text and message.get("text"):
            act.append(("Copy", lambda: (self.get_clipboard().set(message["text"]), self.composer.say("Copied"))))
        if known:
            act.append(("Forward…", lambda: self.act("forward", message)))
        if message["me"] and text and age < EDIT_FOR_S:
            act.append(("Edit", lambda: self.composer.edit(message)))
        if known:
            starred = message.get("starred")
            act.append(("Unstar" if starred else "Star", lambda: self.act("unstar" if starred else "star", message)))
            if any(pid == message["id"] for pid, _ in self.pins):
                act.append(("Unpin", lambda: self.act("pin-0", message)))
            else:
                act.append(("Pin…", ("Pin for", [(name, lambda s=seconds: self.act(f"pin-{s}", message))
                                                 for name, seconds in PIN_FOR])))
            if message["me"]:
                act.append(("Info", lambda: self.act("info", message)))
        whom = [("Delete for me", lambda: self.act("delete-me", message), "danger")]
        if known and message["me"] and age < DELETE_FOR_S:
            whom.insert(0, ("Delete for everyone", lambda: self.act("delete-all", message), "danger"))
        delete.append(("Delete…", ("Delete this message?", whom), "danger"))
        choices = []
        for group in filter(None, (answer, act, delete)):
            choices += [None, *group] if choices else group
        return choices

    def reactions_for(self, bubble, close) -> Gtk.Widget:
        """The emoji to answer a message with (over its menu, or alone over it from its React button):
        the usual few, and + for any other (the emoji panel). close(): put them away."""
        message_id = bubble.message["id"]

        def react(emoji: str) -> None:
            close()
            self.react(message_id, emoji)

        def any_emoji() -> None:
            close()
            self.pick_emoji(lambda emoji: self.react(message_id, emoji))
        return reaction_row(react, any_emoji if self.pick_emoji is not None else None)

    # ── what an app adds (apps/<app>/ fills these; a chat opened again starts without) ──

    def set_bar(self, widget: Gtk.Widget | None) -> None:
        """A bar over the messages, under the pinned one (a forum's topics); None: none."""
        set_only_child(self.bar, widget)

    def set_footer(self, widget: Gtk.Widget | None) -> None:
        """Something in the composer's place (a channel you can't write in: Mute); None:
        the composer again."""
        set_only_child(self.footer, widget)
        self.composer.set_visible(widget is None)

    def set_topic(self, topic: int | None) -> None:
        """Only the messages in one of a forum's topics (message["topic"]); None: all."""
        self.topic = topic
        self.stuck = True
        shown = {b.widget: b for b in self.bubbles.values()}
        day, any_in_day = None, False
        child = self.list.get_first_child()
        while child is not None:
            if child.has_css_class("day"):
                if day is not None:
                    day.set_visible(any_in_day)  # (a day's line only over a day with some of it)
                day, any_in_day = child, False
            elif child in shown:
                visible = self.in_topic(shown[child].message)
                child.set_visible(visible)
                any_in_day |= visible
            child = child.get_next_sibling()
        if day is not None:
            day.set_visible(any_in_day)

    def in_topic(self, message: dict) -> bool:
        return self.topic is None or message.get("topic", 0) == self.topic

    def press(self, bubble: Bubble, row: int, column: int) -> None:
        """One of a bot's buttons under a message: the bot's answer, if it has one, said
        where things are said."""
        if self.service is None or self.chat is None:
            return
        self.service.press(self.chat["id"], bubble.message["id"], row, column,
                           then=lambda answer: answer and self.complain(answer), failed=self.complain)

    def complain(self, why: str) -> None:
        self.composer.say(why[:1].upper() + why[1:])

    def edit(self, message_id: str, text: str) -> None:
        if self.service is not None:
            self.service.edit(self.chat["id"], message_id, text, failed=self.complain)

    def act(self, what: str, message: dict) -> None:
        """What a message's menu (or the composer) asked for: forward it, pin, star or
        delete it, about it; share a contact or a place."""
        if self.service is None:
            return
        service, chat_id = self.service, self.chat["id"]
        if what == "forward":
            def picked(to: dict) -> None:
                service.forward(chat_id, message["id"], to["id"],
                                then=lambda _id: self.composer.say(f"Forwarded to {to['name']}"),
                                failed=self.complain)
            self.forwarding.ask(service, picked)
        elif what.startswith("pin-"):
            self.pin(message, int(what.split("-", 1)[1]))
        elif what == "share-contact":
            def chosen(person: dict) -> None:
                service.call("SendContact", "(ss)", (chat_id, person["id"]),
                             then=lambda _id: None, failed=self.complain)
            self.forwarding.ask(service, chosen, title="Share a contact", people_only=True)
        elif what == "share-place":
            service.call("SendPlace", "(sddss)", (chat_id, message["latitude"], message["longitude"],
                                                  message["name"], message["address"]),
                         then=lambda _id: None, failed=self.complain)
        elif what == "info":
            def got(rows) -> None:
                bubble = self.bubbles.get(message["id"])
                bubble = self.shown_as(bubble) if bubble is not None else None
                if self.service is service and bubble is not None and bubble.widget.get_mapped():
                    msginfo.show(bubble.holder, rows, bool(self.chat.get("group")), message.get("kind") == "voice",
                                 held=bubble.row)
            service.call("MessageInfo", "(ss)", (chat_id, message["id"]), then=got,
                         failed=self.complain)
        elif what in ("star", "unstar"):
            service.call("Star", "(ssb)", (chat_id, message["id"], what == "star"), failed=self.complain)
        else:
            service.delete(chat_id, message["id"], what == "delete-all", failed=self.complain)

    def typing(self, what: str) -> None:
        if self.service is not None and self.chat is not None:
            self.service.typing(self.chat["id"], what)

    def record(self, how: str) -> None:
        """The composer's microphone: "start", then "send" or "cancel"."""
        if self.service is None:
            return
        if how == "start":
            def failed(why: str) -> None:
                self.composer.record_end("cancel")
                self.complain(why)
            self.service.record(self.chat["id"], failed=failed)
        else:
            self.stuck = how == "send" or self.stuck
            self.service.stop_recording(how == "send", failed=self.complain if how == "send" else None)

    # ── who is there ──

    def show_about(self, text: str) -> None:
        if self.on_about is not None:
            self.on_about(text)
        else:
            self.about_line.set_label(text)
            self.about_line.set_visible(bool(text))
        self.show_typing(any(what == "typing" for what, _timer in self.about.doing.values()))

    def show_typing(self, typing: bool) -> None:
        """Someone typing: three hopping dots in a bubble of theirs, at the end."""
        if typing and self.typing_row is None and self.chat is not None:
            row = box(False, "msg", "typing", halign=Gtk.Align.START)
            bubble = box(False, "bubble", "theirs")
            bubble.append(Loader(small=True, valign=Gtk.Align.CENTER))
            row.append(bubble)
            self.typing_row = Arrive(row) if self.get_mapped() else row
            self.list.append(self.typing_row)
        elif not typing and self.typing_row is not None:
            self.list.remove(self.typing_row)
            self.typing_row = None

    def on_presence(self, service, what: str, args) -> None:
        """The daemon's Activity (chat, who, what) and Presence (chat, online, last seen)."""
        if service is not self.service or self.chat is None or args[0] != self.chat["id"]:
            return
        if what == "Activity":
            self.about.activity(args[1], args[2])
        else:
            self.about.seen(args[1], args[2])
