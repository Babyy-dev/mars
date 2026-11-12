"""Thread: one conversation, newest at the bottom, and the field to answer in. The same in
the peek panel and the Inbox window.

It asks its service for the last messages when a chat opens, older ones when scrolled to
the top (and of the phone, when the daemon has no more), and adds each new one as the
daemon reports it. It stays at the bottom while you are there, and holds still when you
have scrolled up to read.

While it is being looked at (attend(): its window is the one in use) the daemon is told
which chat is on screen, every so often: it sends no notification for that one, and what
arrives is read as it shows. Told nothing for a while, the daemon notifies again, so a
shell that died can't keep a chat quiet."""

from gi.repository import Gio, GLib, Gtk

from mars_shell.shared.elastic import elastic
from mars_shell.shared.rows import box, label

from .bubble import Bubble
from .compose import Composer
from .look import SENT, day_name, day_start
from .more import About, ForwardPicker

PAGE = 40            # messages asked for at a time
RUN_S = 300          # two from one sender this close together read as one run
NEAR_BOTTOM = 60     # px: within this of the end counts as "at the bottom"
NEAR_TOP = 120       # px: this close to the start, older ones are fetched
VIEWING_S = 20       # how often the daemon is told the chat is still on screen
FETCHING = 2         # photos fetched at once, as they come into the list


class Thread(Gtk.Box):
    """open(service, chat) shows a conversation; close() lets its rows go. on_read(service,
    chat): it was looked at (open, and at the bottom). chars: a bubble's width, in characters.
    attach_button=False: no button for the file chooser (a layer that holds the keyboard
    would keep it from the chooser's window); pasting and dropping a file still attach it."""

    def __init__(self, on_read=None, chars: int = 34, attach_button: bool = True, on_about=None, **kw):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, **kw)
        self.on_read, self.chars, self.on_about = on_read, chars, on_about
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
        self.keep_from_end = None  # older ones are being put in above: hold what's in view
        self.settling = False      # moving it ourselves
        self.settle_tick = 0       # a move waiting for the next frame
        wrap = elastic(self.scroller)
        wrap.set_vexpand(True)  # (a plain Gtk.Widget doesn't pass its child's on)
        self.append(wrap)

        # who is typing, or whether they are there: said here, or by whoever shows the
        # chat's name (on_about)
        self.about_line = label("", "about", visible=False)
        self.about = About(self.show_about)
        self.append(self.about_line)
        self.forwarding = ForwardPicker()
        self.append(self.forwarding)
        self.composer = Composer(self.send, self.react, attach_button=attach_button, on_edit=self.edit,
                                 on_act=self.act, on_typing=self.typing, on_record=self.record)
        self.composer.accept_drops(self)
        self.append(self.composer)

    # ── a chat, opened and closed ──

    def open(self, service, chat: dict) -> None:
        self.close()
        self.service, self.chat = service, chat
        self.about.reset(bool(chat.get("group")))
        self.serial += 1
        self.stuck = True
        self.loading = True
        self.list.set_opacity(0)
        serial = self.serial
        service.messages(chat["id"], lambda rows: self.on_page(serial, rows, first=True), limit=PAGE)
        self.tell_viewing()

    def attend(self, attended: bool) -> None:
        """Whether anyone is looking (the window is the active one)."""
        if attended == self.attended:
            return
        self.attended = attended
        self.tell_viewing()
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
        self.composer.clear()  # (while there is still a chat to take "typing" back from)
        if self.service is not None:
            self.service.viewing("")
        self.service = self.chat = None
        self.serial += 1
        while child := self.list.get_first_child():
            self.list.remove(child)
        self.bubbles = {}
        self.to_fetch, self.fetching = [], 0
        self.first = self.last = None
        self.more = self.loading = self.asked_phone = False
        self.forwarding.close()
        self.about.reset()
        self.stop_playing()
        self.play_when_here = None

    def focus_field(self) -> None:
        self.composer.focus()

    def step_back(self) -> bool:
        """Escape: out of a reply, a reaction or a held file first. False if there was none."""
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
            for message in rows:
                self.add(message)
            self.read()
            if not rows:
                self.list.set_opacity(1)  # (nothing to settle: what comes shows at once)
            return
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

    def place(self, message: dict, previous: dict | None, before=None) -> None:
        """Build the message's bubble (and a day line when it starts a day), put before `before`
        (None: at the end)."""
        def put(widget):
            if before is None:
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
        put(bubble.widget)
        self.want(bubble)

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
                      on_react=lambda bubble: self.composer.react_to(bubble.message), on_play=self.play,
                      on_more=lambda bubble: self.composer.act_on(bubble.message))

    def add(self, message: dict) -> None:
        """A message at the end: one the page brought, or a new one."""
        known = self.bubbles.get(message["id"])
        if known is not None:
            self.redo(known, message)
            return
        self.place(message, self.last)
        self.last = message
        if self.first is None:
            self.first = message

    def on_message(self, service, chat_id: str, message: dict) -> None:
        """The daemon's Message signal."""
        if service is not self.service or self.chat is None or chat_id != self.chat["id"]:
            return
        new = message["id"] not in self.bubbles
        self.add(message)
        if new and not message["me"]:
            self.chat["unread"] = self.chat.get("unread", 0) + 1
            self.about.said(message.get("name", ""))
        if self.stuck:
            self.read()

    def redo(self, old: Bubble, message: dict) -> None:
        """The same message again, changed (edited, or its photo has been fetched): a new
        bubble in the old one's place."""
        if message == old.message:
            return
        new = self.bubble(message, old.run)
        self.list.insert_child_after(new.widget, old.widget)
        self.list.remove(old.widget)
        self.bubbles[message["id"]] = new
        self.want(new)
        for known in (self.first, self.last):
            if known is not None and known["id"] == message["id"]:
                known.update(message)

    def on_deleted(self, service, chat_id: str, message_id: str) -> None:
        bubble = self.bubbles.get(message_id)
        if service is self.service and self.chat is not None and chat_id == self.chat["id"] and bubble:
            if self.player is not None and self.player[0] == message_id:
                self.stop_playing()
            self.list.remove(bubble.widget)
            del self.bubbles[message_id]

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

    def fetch_media(self, bubble: Bubble, quiet: bool = False) -> None:
        """A photo or a file not fetched yet: ask the daemon for it, and show (or open) it
        when it has come. quiet: fetched by itself, not asked for; nothing said if it fails."""
        if self.service is None:
            return
        serial, message = self.serial, bubble.message
        picture = message.get("kind") in ("image", "sticker")
        if not quiet:
            bubble.stamp.set_label("Fetching…")  # (its time is back when it's here, or couldn't come)

        def settled() -> None:
            if quiet and serial == self.serial:
                self.fetching -= 1
                self.fetch_next()

        def got(path):
            settled()
            if serial != self.serial or self.bubbles.get(message["id"]) is not bubble:
                return
            bubble.set_status(message.get("status", SENT))
            if path and (picture or bubble.play_button is not None):
                self.redo(bubble, dict(message, media=path))  # (the bubble again, around what it now has)
                if self.play_when_here == message["id"]:
                    self.play_when_here = None
                    self.play(self.bubbles[message["id"]])
            elif path and not quiet:
                Gtk.FileLauncher.new(Gio.File.new_for_path(path)).launch(None, None, None)

        def failed(why: str) -> None:
            settled()
            if quiet:
                self.unfetchable.add(message["id"])
                return
            if serial == self.serial and self.bubbles.get(message["id"]) is bubble:
                bubble.set_status(message.get("status", SENT))
                bubble.bubble.set_tooltip_text(f"Couldn't fetch it: {why}")
                self.composer.say("Couldn't fetch it")
        self.service.media(self.chat["id"], message["id"], got, failed)

    # ── voice notes and songs, played in place ──

    def stop_playing(self) -> None:
        if self.player is None:
            return
        message_id, media = self.player
        self.player = None
        media.pause()
        media.clear()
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
        media = Gtk.MediaFile.new_for_filename(message["media"])
        self.player = (message["id"], media)

        def moved(media, _pspec=None):
            if self.player is None or self.player[1] is not media:
                return
            shown = self.bubbles.get(message["id"])
            if media.get_ended() or media.get_error() is not None:
                self.stop_playing()
            elif shown is not None:
                shown.show_playing(media.get_playing(), media.get_timestamp() / 1e6, media.get_duration() / 1e6)
        for change in ("notify::timestamp", "notify::playing", "notify::ended", "notify::duration", "notify::error"):
            media.connect(change, moved)
        media.play()

    # ── scrolling ──

    def on_scrolled(self, adj) -> None:
        if self.settling:  # our own move, not a look elsewhere
            return
        self.stuck = adj.get_value() >= adj.get_upper() - adj.get_page_size() - NEAR_BOTTOM
        if self.stuck and self.chat is not None:
            self.read()
        self.load_older()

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
        return GLib.SOURCE_REMOVE

    def move(self, value: float) -> None:
        self.settling = True
        self.adj.set_value(value)
        self.settling = False

    # ── answering (the composer's on_send and on_react) ──

    def send(self, text: str, path: str | None, reply: str) -> None:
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
        else:
            service.send(chat_id, text, failed=failed, reply_to=reply)

    def react(self, message_id: str, emoji: str) -> None:
        if self.service is not None:
            self.service.react(self.chat["id"], message_id, emoji)

    def complain(self, why: str) -> None:
        self.composer.say(why[:1].upper() + why[1:])

    def edit(self, message_id: str, text: str) -> None:
        if self.service is not None:
            self.service.edit(self.chat["id"], message_id, text, failed=self.complain)

    def act(self, what: str, message: dict) -> None:
        """The composer's "what else": delete the message, or ask where to forward it."""
        if self.service is None:
            return
        service, chat_id = self.service, self.chat["id"]
        if what == "forward":
            def picked(to: dict) -> None:
                service.forward(chat_id, message["id"], to["id"],
                                then=lambda _id: self.composer.say(f"Forwarded to {to['name']}"),
                                failed=self.complain)
            self.forwarding.ask(service, picked)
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

    def on_presence(self, service, what: str, args) -> None:
        """The daemon's Activity (chat, who, what) and Presence (chat, online, last seen)."""
        if service is not self.service or self.chat is None or args[0] != self.chat["id"]:
            return
        if what == "Activity":
            self.about.activity(args[1], args[2])
        else:
            self.about.seen(args[1], args[2])
