"""Status: the day's posts of the people you have, and yours, in the Inbox window.

    (+)    (A)    (B)    (C)  ...     the strip, over the chat list: whoever posted, ringed
    You    Alice   Frank   Olivia        in the accent while some of it is unseen

A click on someone shows their posts over the whole window, one after another
(StatusViewer), from the first one not seen yet:

    ▬▬▬▬▬ ▬▬▬ ▭▭▭▭▭                    one bar per post, the shown one filling as it plays
    (A) Alice  2 h ago              [x]
         the line on its colour / the photo / the video / the voice note
                  its caption
    [ Reply to Alice…                 ]     yours: [Seen by 4] [Add] [Delete]

A click on the left third goes back, anywhere else on; Left and Right do the same, held
down (or Space) pauses, Escape closes. Each post of theirs is marked seen as it's shown
(the daemon tells them, unless your read receipts are off). A line or a photo stays
SHOW_S (a long line longer); a video or a voice note as long as it lasts. After the last
of someone's, the next person with something unseen follows.

Yours: "You" in the strip (or Add, under your own) asks what to post (StatusComposer): a
line on a colour (the colour button steps through COLOURS), or a photo or a video with a
caption. It goes to whom your phone's Status privacy says.

Posts are the messages of the chat "status@broadcast" (ListMessages, and its Message and
Deleted signals, as any chat's); StatusBook keeps them, a day long."""

import time

from gi.repository import Gdk, Gio, GLib, Gtk, Pango

from mars_shell.shared import menu
from mars_shell.shared.avatar import Avatar
from mars_shell.shared.motion import press
from mars_shell.shared.rows import box, label

from ...chat import msginfo
from ...look import GLYPH_CLOSE, GLYPH_MORE, GLYPH_PAUSE, GLYPH_PLAY, GLYPH_PLUS, KIND_GLYPHS, days_ago
from ...chat.photo import Photo
from ...chat.players import PLAYERS

STATUS_CHAT = "status@broadcast"
HAS_STATUS = ("WhatsApp",)  # the services that have it
LASTS = 24 * 3600          # s: how long a post lasts
SHOW_S = 5.0               # a line or a photo is shown this long
PER_CHAR_S = 0.045         # and a long line this much longer for each character past READ_FREE
READ_FREE = 80
TICK_MS = 40               # the bar's step
HOLD_MS = 220              # a press longer than this pauses, and doesn't step
ASKED = 400                # posts asked for at once
FACE = 46                  # px, a face in the strip
# the colours a line can be posted on (WhatsApp's own kind of set)
COLOURS = (0x54C265, 0x5696FF, 0x8294CA, 0xA62C71, 0x90A841, 0xC1A03F, 0xE3A33D, 0xFF7B6B,
           0x6E267B, 0x243640, 0x7ACBA5, 0x26C4DC)
GLYPH_PALETTE = "\U000F03D8"
GLYPH_EYE = "\U000F0208"
GLYPH_DELETE = "\U000F01B4"
GLYPH_IMAGE = "\U000F02E9"


def ago(t: int) -> str:
    """How long ago a post was posted: "now", "12 min ago", "3 h ago", "yesterday 21:40"."""
    seconds = max(0, int(time.time()) - t)
    if seconds < 60:
        return "now"
    if seconds < 3600:
        return f"{seconds // 60} min ago"
    if days_ago(t) <= 0:
        return f"{seconds // 3600} h ago"
    return "yesterday " + time.strftime("%H:%M", time.localtime(t))


def colour(value: int) -> str:
    return f"#{value & 0xFFFFFF:06x}"


def upright(card: Gtk.Widget) -> Gtk.AspectFrame:
    """A line's card the shape of a phone's screen, as it was made to be seen."""
    return Gtk.AspectFrame(child=card, ratio=9 / 16, obey_child=False, hexpand=True, vexpand=True)


class Person:
    """Whoever posted (or you), with their posts oldest first."""

    def __init__(self, service, sender: str, me: bool):
        self.service, self.sender, self.me = service, sender, me
        self.posts: list[dict] = []
        self.name = "My status" if me else sender
        self.picture = ""
        self.muted = False  # their posts kept to the end, quiet (muted on any of your devices)

    @property
    def key(self) -> tuple:
        return (self.service.name, "" if self.me else self.sender)

    @property
    def unseen(self) -> bool:
        """Something of theirs not looked at yet (never said of someone muted)."""
        return not self.me and not self.muted and any(int(p.get("status", 0)) < 3 for p in self.posts)

    @property
    def latest(self) -> int:
        return max((int(p.get("ts", 0)) for p in self.posts), default=0)

    def first_unseen(self) -> int:
        for i, post in enumerate(self.posts):
            if int(post.get("status", 0)) < 3:
                return i
        return 0


class StatusBook:
    """The day's posts of every service that has them; on_changed() when they change."""

    def __init__(self, on_changed):
        self.on_changed = on_changed
        self.posts: dict[tuple, dict] = {}  # (service name, id) -> post (with "service": the Service)
        self.faces: dict[tuple, tuple[str, str]] = {}  # (service name, sender) -> (name, picture)
        self.muted: set[tuple] = set()  # (service name, sender): whose Status is muted

    def load(self, services) -> None:
        for service in services:
            service.messages(STATUS_CHAT, lambda rows, s=service: self.got(s, rows), limit=ASKED)
            service.call("MutedStatuses", None, (), then=lambda ids, s=service: self.got_muted(s, ids),
                         failed=lambda _why: None)  # (a service without Status mutes: none)

    def got_muted(self, service, ids) -> None:
        self.muted = {k for k in self.muted if k[0] != service.name} | {(service.name, i) for i in ids or ()}
        self.on_changed()

    def mute(self, person: "Person", muted: bool, failed=None) -> None:
        """Their Status muted (to the end of the row, quiet) or shown again, on every device."""
        key = (person.service.name, person.sender)

        def done(_result) -> None:
            (self.muted.add if muted else self.muted.discard)(key)
            self.on_changed()
        person.service.call("MuteStatus", "(sb)", (person.sender, muted), then=done, failed=failed)

    def got(self, service, rows) -> None:
        for k in [k for k in self.posts if k[0] == service.name]:
            del self.posts[k]
        for row in rows or ():
            self.posts[(service.name, row["id"])] = dict(row, service=service)
        self.on_changed()

    def on_message(self, service, chat: str, message: dict) -> bool:
        if chat != STATUS_CHAT:
            return False
        self.posts[(service.name, message["id"])] = dict(message, service=service)
        self.on_changed()
        return True

    def on_deleted(self, service, chat: str, message_id: str) -> bool:
        if chat != STATUS_CHAT:
            return False
        if self.posts.pop((service.name, message_id), None) is not None:
            self.on_changed()
        return True

    def drop(self, service_name: str) -> None:
        for k in [k for k in self.posts if k[0] == service_name]:
            del self.posts[k]
        self.on_changed()

    def people(self) -> list[Person]:
        """Everyone with a post of the day: yours first (one per service), then whoever has
        something unseen, the latest first, then the rest; whoever is muted last."""
        since = time.time() - LASTS
        found: dict[tuple, Person] = {}
        for post in sorted(self.posts.values(), key=lambda p: (p.get("ts", 0), p["id"])):
            if post.get("ts", 0) < since or post.get("kind") == "deleted":
                continue
            me = bool(post.get("me"))
            person_key = (post["service"].name, "" if me else post.get("sender", ""))
            person = found.get(person_key)
            if person is None:
                person = found[person_key] = Person(post["service"], post.get("sender", ""), me)
                if not me:
                    person.name = post.get("name") or post.get("sender", "")
                    face = self.faces.get(person_key)
                    if face:
                        person.name, person.picture = face[0] or person.name, face[1]
            person.posts.append(post)
        people = list(found.values())
        for person in people:
            person.muted = not person.me and (person.service.name, person.sender) in self.muted
        people.sort(key=lambda p: (not p.me, p.muted, not p.unseen, -p.latest))
        return people

    def face(self, person: Person, then) -> None:
        """Their name and picture as their chat has them (asked once): then(person)."""
        person_key = person.key
        if person.me or person_key in self.faces:
            return

        def got(chat) -> None:
            if chat:
                self.faces[person_key] = (chat.get("name", ""), chat.get("picture", ""))
                person.name = chat.get("name") or person.name
                person.picture = chat.get("picture", "")
                then(person)
        self.faces[person_key] = ("", "")  # (asked: not again)
        person.service.chat(person.sender, got)


class StatusStrip(Gtk.Box):
    """The faces of whoever posted, in a row that scrolls sideways; "You" first.
    on_open(person) for a face, on_post() for "You" with nothing posted yet."""

    def __init__(self, book: StatusBook, on_open, on_post):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["status-strip"])
        self.book, self.on_open, self.on_post = book, on_open, on_post
        self.row = box(False, spacing=2)
        self.scroller = Gtk.ScrolledWindow(child=self.row, vscrollbar_policy=Gtk.PolicyType.NEVER,
                                           hscrollbar_policy=Gtk.PolicyType.EXTERNAL, propagate_natural_height=True)
        # a mouse's wheel goes along the row
        wheel = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL)
        wheel.connect("scroll", self.on_wheel)
        self.scroller.add_controller(wheel)
        self.append(self.scroller)
        self.services: list = []

    def on_wheel(self, _controller, _dx, dy) -> bool:
        along = self.scroller.get_hadjustment()
        along.set_value(along.get_value() + dy * 48)
        return True

    def show(self, services: list) -> None:
        """The row as the book has it now, for these (connected) services."""
        self.services = services
        while child := self.row.get_first_child():
            self.row.remove(child)
        people = self.book.people()
        if not services:
            self.set_visible(False)
            return
        self.set_visible(True)
        if not any(p.me for p in people):
            self.row.append(self.item(None))
        divided = False
        for person in people:
            if person.muted and not divided:  # (the muted after a line, as "Muted updates")
                divided = True
                self.row.append(Gtk.Separator(orientation=Gtk.Orientation.VERTICAL, css_classes=["muted-gap"]))
            self.row.append(self.item(person))
            self.book.face(person, lambda _p: self.show(self.services))

    def item(self, person: Person | None) -> Gtk.Widget:
        """One face: a person's (ringed while unseen), yours (with + while you've posted
        nothing), or (None) yours with nothing posted."""
        mine = person is None or person.me
        face = Avatar(FACE)
        face.set("You" if mine else person.name, "" if mine else person.picture)
        ring = box(False, "ring", halign=Gtk.Align.CENTER)
        if person is not None and person.unseen:
            ring.add_css_class("unseen")
        elif person is not None:
            ring.add_css_class("seen")
        ring.append(face)
        over = Gtk.Overlay(child=ring, halign=Gtk.Align.CENTER)
        if person is None:
            plus = label(GLYPH_PLUS, "badge", "on", "small", xalign=0.5, halign=Gtk.Align.END, valign=Gtk.Align.END)
            over.add_overlay(plus)
        column = box(True, spacing=4)
        column.append(over)
        name = "You" if mine else person.name.split()[0] if person.name.split() else person.name
        column.append(label(name, "name", xalign=0.5, ellipsize=Pango.EllipsizeMode.END, max_width_chars=7,
                            width_chars=7))
        button = Gtk.Button(child=column, css_classes=["plain", "status-face"], focusable=False)
        if person is not None and person.muted:
            button.add_css_class("muted")
        if person is None:
            button.set_tooltip_text("Post a Status")
            button.connect("clicked", lambda _b: self.on_post(self.services[0] if self.services else None))
        else:
            when = ago(person.latest)
            muted = " · muted" if person.muted else ""
            button.set_tooltip_text(f"My status · {when}" if mine else f"{person.name} · {when}{muted}")
            button.connect("clicked", lambda _b: self.on_open(person))
        return press(button)


class TextCard(Gtk.Box):
    """A line on its colour, the way a text post shows: big, centred, wrapped."""

    providers: dict[str, Gtk.CssProvider] = {}  # (one each, kept: the window is built again and again)

    def __init__(self, name: str):
        self.name = f"status-text-{name}"  # (its colour is its own: a class of its own)
        super().__init__(css_classes=["status-text", self.name], hexpand=True, vexpand=True)
        self.provider = TextCard.providers.get(self.name)
        if self.provider is None:
            self.provider = TextCard.providers[self.name] = Gtk.CssProvider()
            Gtk.StyleContext.add_provider_for_display(Gdk.Display.get_default(), self.provider,
                                                      Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION + 1)
        self.text = label("", "line", xalign=0.5, wrap=True, justify=Gtk.Justification.CENTER,
                          halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER, hexpand=True, max_width_chars=28,
                          wrap_mode=Pango.WrapMode.WORD_CHAR)
        self.append(self.text)

    def show(self, text: str, background: str) -> None:
        self.text.set_label(text)
        size = 34 if len(text) < 60 else 26 if len(text) < 160 else 19
        self.provider.load_from_string(
            f".{self.name} {{ background-color: {background or '#243640'}; }}"
            f" .{self.name} .line {{ font-size: {size}px; }}")


class StatusViewer(Gtk.Box):
    """Someone's posts, one after another, over the whole window. open(people, person)
    starts at their first unseen; on_post(service) asks for a post of yours (Add);
    on_closed() once it's put away."""

    def __init__(self, on_post, on_closed, on_mute=None):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["status-viewer"], visible=False)
        self.on_post, self.on_closed, self.on_mute = on_post, on_closed, on_mute
        self.people: list[Person] = []
        self.person: Person | None = None
        self.index = 0
        self.elapsed = 0.0       # s into the shown post
        self.length = SHOW_S     # s it lasts
        self.ticking = 0
        self.paused = False
        self.waiting = False     # its picture or its sound isn't here yet: the clock waits
        self.media = None        # a video's or a voice note's player
        self.pressed_at = 0
        self.showing = 0         # which post's fetch is still wanted

        top = box(True, "status-top")
        self.bars = box(False, "bars", spacing=4, homogeneous=True)
        top.append(self.bars)
        head = box(False, "head", spacing=10)
        self.face = Avatar(36)
        head.append(self.face)
        words = box(True, valign=Gtk.Align.CENTER, hexpand=True)
        self.who = label("", "title", xalign=0)
        self.when = label("", "sub", xalign=0)
        words.append(self.who)
        words.append(self.when)
        head.append(words)
        self.pause_button = Gtk.Button(label=GLYPH_PAUSE, css_classes=["icon"], tooltip_text="Pause (Space)",
                                       focusable=False, valign=Gtk.Align.CENTER)
        self.pause_button.connect("clicked", lambda _b: self.set_paused(not self.paused))
        head.append(self.pause_button)
        # theirs: mute (or unmute) what they post, in a menu
        self.more_button = Gtk.Button(label=GLYPH_MORE, css_classes=["icon"], tooltip_text="More", focusable=False,
                                      valign=Gtk.Align.CENTER, visible=False)
        self.more_button.connect("clicked", lambda b: self.hold(menu.under(b, self.more_choices)))
        head.append(self.more_button)
        close = Gtk.Button(label=GLYPH_CLOSE, css_classes=["icon"], tooltip_text="Close (Escape)", focusable=False,
                           valign=Gtk.Align.CENTER)
        close.connect("clicked", lambda _b: self.close())
        head.append(close)
        top.append(head)
        self.append(top)

        # the post itself
        self.stage = Gtk.Stack(transition_type=Gtk.StackTransitionType.CROSSFADE, transition_duration=140,
                               hexpand=True, vexpand=True, css_classes=["status-stage"])
        self.text_card = TextCard("viewer")
        self.stage.add_named(upright(self.text_card), "text")
        self.photo = Photo(None, 400, 400, fit=True, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.stage.add_named(self.photo, "image")
        self.picture = Gtk.Picture(content_fit=Gtk.ContentFit.CONTAIN, hexpand=True, vexpand=True)
        self.stage.add_named(self.picture, "video")
        voice = box(True, valign=Gtk.Align.CENTER, halign=Gtk.Align.CENTER, spacing=10)
        voice.append(label(KIND_GLYPHS.get("voice", GLYPH_PLAY), "glyph", "voice-glyph", xalign=0.5))
        voice.append(label("Voice note", "sub", xalign=0.5))
        self.stage.add_named(voice, "voice")
        gone = box(True, valign=Gtk.Align.CENTER, halign=Gtk.Align.CENTER)
        self.gone_label = label("Not here yet", "sub", xalign=0.5)
        gone.append(self.gone_label)
        self.stage.add_named(gone, "missing")
        stage_over = Gtk.Overlay(child=self.stage, vexpand=True)
        clicks = Gtk.GestureClick()
        clicks.connect("pressed", self.on_pressed)
        clicks.connect("released", self.on_released)
        stage_over.add_controller(clicks)
        self.stage_over = stage_over
        self.append(stage_over)

        self.caption = label("", "caption", xalign=0.5, wrap=True, justify=Gtk.Justification.CENTER,
                             wrap_mode=Pango.WrapMode.WORD_CHAR, visible=False)
        self.append(self.caption)

        # theirs: a reply; yours: who saw it, another, delete
        self.foot = box(False, "status-foot", spacing=8, halign=Gtk.Align.CENTER)
        self.reply = Gtk.Entry(css_classes=["reply"], hexpand=True, width_request=420)
        self.reply.connect("activate", lambda _e: self.send_reply())
        focus = Gtk.EventControllerFocus()
        focus.connect("enter", lambda _c: self.set_paused(True))
        focus.connect("leave", lambda _c: self.set_paused(False))
        self.reply.add_controller(focus)
        self.foot.append(self.reply)
        self.seen_button = Gtk.Button(css_classes=["pill", "seen-by"], focusable=False)
        self.seen_button.connect("clicked", lambda _b: self.show_seen())
        self.add_button = Gtk.Button(label=f"{GLYPH_PLUS}  Add", css_classes=["pill"], focusable=False)
        self.add_button.connect("clicked", lambda _b: self.add())
        self.delete_button = Gtk.Button(label=GLYPH_DELETE, css_classes=["pill", "glyphed"], focusable=False,
                                        tooltip_text="Delete this post")
        self.delete_button.connect("clicked", lambda _b: self.delete())
        for button in (self.seen_button, self.add_button, self.delete_button):
            self.foot.append(press(button))
        self.said = label("", "sub", "said", xalign=0.5)
        self.append(self.foot)
        self.append(self.said)

    # ── showing ──

    def open(self, people: list[Person], person: Person) -> None:
        self.people = people
        self.set_visible(True)
        self.go(person, person.first_unseen())
        if not self.ticking:
            self.ticking = GLib.timeout_add(TICK_MS, self.tick)

    def refresh(self, people: list[Person]) -> None:
        """The book changed (a post came, went, was seen): the one shown stays."""
        if not self.get_visible() or self.person is None:
            return
        self.people = people
        now = next((p for p in people if p.key == self.person.key), None)
        if now is None:
            return self.close()
        shown = self.post()
        self.person = now
        ids = [p["id"] for p in now.posts]
        if shown and shown["id"] in ids:
            self.index = ids.index(shown["id"])
            self.fill_bars()
            self.show_foot()
        else:
            self.go(now, min(self.index, len(now.posts) - 1))

    def post(self) -> dict | None:
        if self.person is None or not (0 <= self.index < len(self.person.posts)):
            return None
        return self.person.posts[self.index]

    def go(self, person: Person, index: int) -> None:
        self.stop_media()
        self.person, self.index = person, max(0, min(index, len(person.posts) - 1))
        post = self.post()
        if post is None:
            return self.close()
        self.elapsed, self.length, self.waiting = 0.0, SHOW_S, False
        self.showing += 1
        self.face.set("You" if person.me else person.name, "" if person.me else person.picture)
        self.who.set_label("My status" if person.me else person.name)
        self.more_button.set_visible(not person.me and self.on_mute is not None)
        self.when.set_label(ago(int(post.get("ts", 0))))
        kind = post.get("kind", "text")
        text = post.get("text", "")
        self.caption.set_visible(False)
        if kind == "text":
            self.text_card.show(text, post.get("background", ""))
            self.stage.set_visible_child_name("text")
            self.length = SHOW_S + max(0, len(text) - READ_FREE) * PER_CHAR_S
        elif kind == "image":
            self.show_caption(text)
            self.fit_photo(post)
            self.stage.set_visible_child_name("image")
            self.with_file(post, self.show_photo)
        elif kind in ("video", "voice", "audio"):
            self.show_caption(text if kind == "video" else "")
            if kind == "video" and post.get("thumb"):
                self.fit_photo(post)
                self.photo.load(post["thumb"])
                self.stage.set_visible_child_name("image")
            elif kind != "video":
                self.stage.set_visible_child_name("voice")
            self.length = max(1.0, float(post.get("seconds") or SHOW_S))
            self.with_file(post, lambda path: self.play(path, kind == "video"))
        else:
            self.gone_label.set_label("Open it on your phone")
            self.stage.set_visible_child_name("missing")
        self.fill_bars()
        self.show_foot()
        self.set_paused(False)
        if not person.me and int(post.get("status", 0)) < 3:
            person.service.call("ViewStatus", "(s)", (post["id"],))

    def show_caption(self, text: str) -> None:
        self.caption.set_label(text)
        self.caption.set_visible(bool(text))

    def fit_photo(self, post: dict) -> None:
        """The photo's place: the stage's size, the picture's shape."""
        w, h = max(1, self.stage_over.get_width()), max(1, self.stage_over.get_height())
        self.photo.size = (w, h)
        self.photo.queue_resize()
        self.photo.set_texture(None)

    def with_file(self, post: dict, then) -> None:
        """then(path) once the post's file is here (fetched if it must be; the clock waits)."""
        if post.get("media"):
            return then(post["media"])
        self.waiting = True
        showing = self.showing

        def got(path) -> None:
            if showing != self.showing:
                return
            self.waiting = False
            if path:
                then(path)
            else:
                self.gone_label.set_label("It couldn't be fetched")
                self.stage.set_visible_child_name("missing")
        post["service"].media(STATUS_CHAT, post["id"], got, failed=lambda _why: got(None), asked=True)

    def show_photo(self, path: str) -> None:
        self.waiting = True
        showing = self.showing

        def done(_ok) -> None:
            if showing == self.showing:
                self.waiting = False
        self.photo.load(path, then=done)

    def play(self, path: str, video: bool) -> None:
        self.stop_media()
        self.waiting = True
        media = self.media = PLAYERS.take(path, notify_prepared=self.on_prepared, notify_ended=self.on_ended)
        if video:
            self.picture.set_paintable(media)
            self.stage.set_visible_child_name("video")
        media.play()

    def on_prepared(self, media, _pspec) -> None:
        if media is not self.media:
            return
        self.waiting = False
        length = media.get_duration() / 1_000_000
        if length > 0:
            self.length = length

    def on_ended(self, media, _pspec) -> None:
        if media is self.media and media.get_ended():
            self.next()

    def stop_media(self) -> None:
        if self.media is not None:
            self.picture.set_paintable(None)
            PLAYERS.give(self.media)
            self.media = None

    def fill_bars(self) -> None:
        while child := self.bars.get_first_child():
            self.bars.remove(child)
        for i, _post in enumerate(self.person.posts):
            bar = Gtk.ProgressBar(css_classes=["status-bar"], hexpand=True,
                                  fraction=1.0 if i < self.index else 0.0)
            self.bars.append(bar)

    def show_foot(self) -> None:
        post, person = self.post(), self.person
        mine = person.me
        self.reply.set_visible(not mine)
        self.reply.set_placeholder_text(f"Reply to {person.name.split()[0] if person.name.split() else person.name}…")
        for button in (self.seen_button, self.add_button, self.delete_button):
            button.get_parent().set_visible(mine)
        if mine and post is not None:
            self.seen_button.set_label(f"{GLYPH_EYE}  Seen by …")
            post_id = post["id"]

            def got(rows) -> None:
                current = self.post()
                if current is not None and current["id"] == post_id:
                    seen = sum(1 for r in rows or () if r[3] or r[4])
                    self.seen_button.set_label(f"{GLYPH_EYE}  Seen by {seen}" if seen else f"{GLYPH_EYE}  Not seen yet")
                    self.seen_rows = rows or []
            self.seen_rows = []
            person.service.call("MessageInfo", "(ss)", (STATUS_CHAT, post_id), then=got)
        self.said.set_label("")

    # ── time ──

    def tick(self) -> bool:
        if not self.get_visible():
            self.ticking = 0
            return GLib.SOURCE_REMOVE
        if self.paused or self.waiting or self.person is None:
            return GLib.SOURCE_CONTINUE
        if self.media is not None:
            at = self.media.get_timestamp() / 1_000_000
            self.elapsed = at
        else:
            self.elapsed += TICK_MS / 1000
        bar = self.bars.get_first_child()
        for _ in range(self.index):
            bar = bar.get_next_sibling() if bar else None
        if bar is not None:
            bar.set_fraction(min(1.0, self.elapsed / max(0.1, self.length)))
        if self.media is None and self.elapsed >= self.length:
            self.next()
        return GLib.SOURCE_CONTINUE

    def set_paused(self, paused: bool) -> None:
        self.paused = paused
        self.pause_button.set_label(GLYPH_PLAY if paused else GLYPH_PAUSE)
        self.pause_button.set_tooltip_text("Play (Space)" if paused else "Pause (Space)")
        if self.media is not None:
            (self.media.pause if paused else self.media.play)()

    def next(self) -> None:
        if self.person is None:
            return
        if self.index + 1 < len(self.person.posts):
            return self.go(self.person, self.index + 1)
        # on to the next person with something unseen (else: done)
        after = self.people[self.people.index(self.person) + 1:] if self.person in self.people else []
        following = next((p for p in after if p.unseen and p.muted == self.person.muted), None)
        if following is None:
            return self.close()
        self.go(following, following.first_unseen())

    def back(self) -> None:
        if self.person is None:
            return
        if self.index > 0:
            return self.go(self.person, self.index - 1)
        before = self.people[:self.people.index(self.person)] if self.person in self.people else []
        if before and not before[-1].me:
            return self.go(before[-1], len(before[-1].posts) - 1)
        self.go(self.person, 0)

    # ── hands ──

    def on_pressed(self, _gesture, _n, _x, _y) -> None:
        self.pressed_at = GLib.get_monotonic_time()
        self.was_paused = self.paused
        self.set_paused(True)

    def on_released(self, _gesture, _n, x, _y) -> None:
        held = (GLib.get_monotonic_time() - self.pressed_at) / 1000
        if held > HOLD_MS:
            self.set_paused(self.was_paused)  # (held: a pause, let go of)
            return
        self.set_paused(False)
        if x < self.stage_over.get_width() / 3:
            self.back()
        else:
            self.next()

    def on_key(self, name: str) -> bool:
        """A key while it's up: True if it took it."""
        if self.reply.has_focus():
            if name == "Escape":
                self.reply.set_text("")
                self.get_root().set_focus(None)
                return True
            return False
        if name == "Escape":
            self.close()
        elif name == "Left":
            self.back()
        elif name == "Right":
            self.next()
        elif name == "space":
            self.set_paused(not self.paused)
        else:
            return False
        return True

    def send_reply(self) -> None:
        text = self.reply.get_text().strip()
        post, person = self.post(), self.person
        if not text or post is None or person is None or person.me:
            return
        self.reply.set_text("")
        self.get_root().set_focus(None)
        first = person.name.split()[0] if person.name.split() else person.name
        # (an answer to this post: it shows quoted over the message in your chat with them)
        person.service.send(person.sender, text, reply_to=post["id"],
                            then=lambda _id: self.said.set_label(f"Sent to {first}"),
                            failed=lambda why: self.said.set_label(why))

    def show_seen(self) -> None:
        self.hold(msginfo.show(self.seen_button, getattr(self, "seen_rows", []), True, False,
                               position=Gtk.PositionType.TOP))

    def add(self) -> None:
        if self.person is not None:
            service = self.person.service
            self.close()
            self.on_post(service)

    def delete(self) -> None:
        """Your post gone for everyone, asked first (in a menu over the button)."""
        post, person = self.post(), self.person
        if post is None or person is None or not person.me:
            return
        self.hold(menu.over(self.delete_button, lambda: [
            ("Delete for everyone", lambda: person.service.call("DeleteStatus", "(s)", (post["id"],),
                                                                failed=lambda why: self.said.set_label(why)),
             "danger")], heading="Delete this post?"))

    def more_choices(self) -> list:
        """Their Status muted or shown again (muted: at the end of the row, quiet)."""
        person = self.person
        if person is None or person.me or self.on_mute is None:
            return []
        first = person.name.split()[0] if person.name.split() else person.name
        if person.muted:
            return [(f"Unmute {first}'s status", lambda: self.on_mute(person, False))]
        return [(f"Mute {first}'s status", lambda: self.on_mute(person, True))]

    def hold(self, pop) -> None:
        """Stay on this post while `pop` (a menu, a card about it) is open: it's what it's about."""
        if pop is not None and not self.paused:
            self.set_paused(True)
            pop.connect("closed", lambda _p: self.set_paused(False))

    def close(self) -> None:
        if not self.get_visible():
            return
        self.stop_media()
        self.set_visible(False)
        self.person = None
        self.showing += 1
        self.photo.set_texture(None)
        if self.ticking:
            GLib.source_remove(self.ticking)
            self.ticking = 0
        self.on_closed()


class StatusComposer(Gtk.Box):
    """A post of yours to make: a line on a colour, or a photo or a video with a caption.
    open(service); on_closed() once it's put away (posted or not)."""

    def __init__(self, on_closed):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["status-viewer", "status-composer"],
                         visible=False)
        self.on_closed = on_closed
        self.service = None
        self.hue = 0
        self.path = ""
        top = box(False, "status-top", spacing=8)
        top.append(label("My status", "title", xalign=0, hexpand=True, valign=Gtk.Align.CENTER))
        self.palette = Gtk.Button(label=GLYPH_PALETTE, css_classes=["icon"], tooltip_text="Another colour",
                                  focusable=False, valign=Gtk.Align.CENTER)
        self.palette.connect("clicked", lambda _b: self.step_colour())
        top.append(self.palette)
        pick = Gtk.Button(label=GLYPH_IMAGE, css_classes=["icon"], tooltip_text="A photo or a video instead",
                          focusable=False, valign=Gtk.Align.CENTER)
        pick.connect("clicked", lambda _b: self.choose_file())
        top.append(pick)
        close = Gtk.Button(label=GLYPH_CLOSE, css_classes=["icon"], tooltip_text="Don't post (Escape)",
                           focusable=False, valign=Gtk.Align.CENTER)
        close.connect("clicked", lambda _b: self.close())
        top.append(close)
        self.append(top)

        self.stage = Gtk.Stack(hexpand=True, vexpand=True, css_classes=["status-stage"])
        self.card = TextCard("composer")
        self.card.text.set_visible(False)
        self.field = Gtk.TextView(css_classes=["status-field"], wrap_mode=Gtk.WrapMode.WORD_CHAR,
                                  justification=Gtk.Justification.CENTER, valign=Gtk.Align.CENTER,
                                  halign=Gtk.Align.FILL, hexpand=True, accepts_tab=False)
        self.field.get_buffer().connect("changed", lambda _b: self.changed())
        self.hint = label("Type a status", "hint", xalign=0.5, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER,
                          can_target=False)
        over = Gtk.Overlay(child=self.field, hexpand=True, valign=Gtk.Align.CENTER)
        over.add_overlay(self.hint)
        self.card.append(over)
        self.stage.add_named(upright(self.card), "text")
        self.photo = Photo(None, 400, 400, fit=True, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.stage.add_named(self.photo, "file")
        self.append(self.stage)

        foot = box(False, "status-foot", spacing=8, halign=Gtk.Align.CENTER)
        self.caption = Gtk.Entry(css_classes=["reply"], placeholder_text="Add a caption", width_request=420,
                                 visible=False)
        self.caption.connect("activate", lambda _e: self.post())
        foot.append(self.caption)
        self.post_button = Gtk.Button(label="Post", css_classes=["pill", "large", "go"], focusable=False)
        self.post_button.connect("clicked", lambda _b: self.post())
        foot.append(press(self.post_button))
        self.append(foot)
        self.said = label("", "sub", "said", xalign=0.5)
        self.append(self.said)

    def open(self, service) -> None:
        self.service = service
        self.path = ""
        self.field.get_buffer().set_text("")
        self.caption.set_text("")
        self.caption.set_visible(False)
        self.palette.set_visible(True)
        self.said.set_label("")
        self.hue = (self.hue + 1) % len(COLOURS)
        self.card.show("", colour(COLOURS[self.hue]))
        self.stage.set_visible_child_name("text")
        self.set_visible(True)
        self.changed()
        self.field.grab_focus()

    def changed(self) -> None:
        empty = not self.text()
        self.hint.set_visible(empty)
        self.post_button.set_sensitive(bool(self.path) or not empty)
        size = len(self.text())
        self.field.remove_css_class("small")
        self.field.remove_css_class("smaller")
        if size >= 160:
            self.field.add_css_class("smaller")
        elif size >= 60:
            self.field.add_css_class("small")

    def text(self) -> str:
        buffer = self.field.get_buffer()
        return buffer.get_text(buffer.get_start_iter(), buffer.get_end_iter(), False).strip()

    def step_colour(self) -> None:
        self.hue = (self.hue + 1) % len(COLOURS)
        self.card.show("", colour(COLOURS[self.hue]))
        self.field.grab_focus()

    def choose_file(self) -> None:
        dialog = Gtk.FileDialog(title="A photo or a video for your Status")
        media = Gtk.FileFilter(name="Photos and videos")
        for mime in ("image/jpeg", "image/png", "video/mp4"):
            media.add_mime_type(mime)
        filters = Gio.ListStore.new(Gtk.FileFilter)
        filters.append(media)
        dialog.set_filters(filters)

        def chosen(dialog, result) -> None:
            try:
                path = dialog.open_finish(result).get_path()
            except GLib.Error:
                return  # (put away)
            self.use_file(path)
        dialog.open(self.get_root(), None, chosen)

    def use_file(self, path: str) -> None:
        self.path = path
        self.palette.set_visible(False)
        self.caption.set_visible(True)
        w, h = max(1, self.stage.get_width()), max(1, self.stage.get_height())
        self.photo.size = (w, h)
        self.photo.queue_resize()
        self.photo.set_texture(None)
        if path.lower().endswith(".mp4"):
            self.stage.set_visible_child_name("file")
            self.said.set_label("A video: " + path.rsplit("/", 1)[-1])
        else:
            self.photo.load(path)
            self.stage.set_visible_child_name("file")
        self.changed()
        self.caption.grab_focus()

    def post(self) -> None:
        if self.service is None or not self.post_button.get_sensitive():
            return
        self.post_button.set_sensitive(False)
        self.said.set_label("Posting…")

        def failed(why: str) -> None:
            self.said.set_label(why)
            self.post_button.set_sensitive(True)
        if self.path:
            self.service.call("PostStatusFile", "(ss)", (self.path, self.caption.get_text().strip()),
                              then=lambda _id: self.close(), failed=failed, timeout=120_000)
        else:
            self.service.call("PostStatus", "(su)", (self.text(), COLOURS[self.hue]),
                              then=lambda _id: self.close(), failed=failed)

    def on_key(self, name: str) -> bool:
        if name == "Escape":
            self.close()
            return True
        if name == "Return" and self.field.has_focus() and not self.path:
            self.post()
            return True
        return False

    def close(self) -> None:
        if not self.get_visible():
            return
        self.set_visible(False)
        self.photo.set_texture(None)
        self.on_closed()
