"""Bubble: one message in a conversation (thread.py lists them). Text with the chat apps'
*bold* and links; a photo or a video in a place its own shape (photo.py), opened in the
viewer by a click (on_view); a GIF and a moving sticker that move in place while the
conversation lets them (move()); a voice note or a song played in place; what it answers, quoted above it; the reactions it got, under it; its time, and for
your own how far it got (sent, delivered, read). Beside it, while the pointer is on its
row, three buttons: answer it, react to it, and its menu (the same as a right click on it)."""

import time
import zlib

from gi.repository import Gdk, Graphene, Gsk, Gtk, Pango

from mars_shell.shared import menu
from mars_shell.shared.avatar import Avatar
from mars_shell.shared.glyphs import GLYPH_SEEN
from mars_shell.shared.rows import box, label

from . import cards
from .photo import STICKER, Moving, Photo, place, preview
from .poll import PollView
from .players import PLAYERS
from ..look import (DELIVERED, FACE, FAILED, GLYPH_DELIVERED, GLYPH_FAILED, GLYPH_MORE, GLYPH_PAUSE, GLYPH_PLAY,
                   GLYPH_REACT, GLYPH_REPLY, GLYPH_SENDING, GLYPH_SENT, KIND_GLYPHS, READ, SENDING, SENT, big, emoji_style,
                   markup, one_time_code)

PICTURES = ("image", "video", "sticker")  # kinds shown as a picture
ALBUM_GAP = 2  # px between an album's photos


def length(seconds: int) -> str:
    return f"{seconds // 3600}:{seconds // 60 % 60:02}:{seconds % 60:02}" if seconds >= 3600 else \
        f"{seconds // 60}:{seconds % 60:02}"


def size_text(size: int) -> str:
    return f"{size / 1e6:.1f} MB" if size >= 1e5 else f"{max(1, round(size / 1e3))} kB"


class Played(Gtk.Widget):
    """How far a voice note has played: a thin line, filled up to there."""

    __gtype_name__ = "MarsInboxPlayed"
    LINE = 3  # px

    def __init__(self, width: int = 120, **kw):
        super().__init__(**kw)
        self.width, self.fraction = width, 0.0

    def set_fraction(self, fraction: float) -> None:
        if fraction != self.fraction:
            self.fraction = fraction
            self.queue_draw()

    def do_measure(self, orientation, _for_size):
        side = self.width if orientation == Gtk.Orientation.HORIZONTAL else self.LINE
        return side, side, -1, -1

    def do_snapshot(self, snap) -> None:
        w, h = self.get_width(), self.get_height()
        color = self.get_color()
        for share, alpha in ((1.0, 0.25), (self.fraction, 1.0)):
            if share <= 0:
                continue
            rect, shape, paint = Graphene.Rect(), Gsk.RoundedRect(), Gdk.RGBA()
            rect.init(0, 0, max(h, w * share), h)
            shape.init_from_rect(rect, h / 2)
            paint.red, paint.green, paint.blue, paint.alpha = color.red, color.green, color.blue, color.alpha * alpha
            snap.push_rounded_clip(shape)
            snap.append_color(paint, rect)
            snap.pop()


Played.set_css_name("played")


class Snug(Gtk.Widget):
    """Its one child, as wide as the child naturally is, whatever height it's given. A box
    holding wrapping words, asked how wide it wants to be at its height, answers "as wide
    as the words in one line", so a bubble whose words wrap at a picture's width (halign
    END or START) was laid out as wide as its caption on one line."""

    __gtype_name__ = "MarsInboxSnug"

    def __init__(self, child: Gtk.Widget, **kw):
        super().__init__(**kw)
        child.set_parent(self)
        self.child = child

    def do_get_request_mode(self):
        return Gtk.SizeRequestMode.HEIGHT_FOR_WIDTH

    def do_measure(self, orientation, for_size):
        if orientation == Gtk.Orientation.HORIZONTAL:
            return self.child.measure(orientation, -1)
        # its height at the width it will have: never more than its natural width
        natural = self.child.measure(Gtk.Orientation.HORIZONTAL, -1)[1]
        return self.child.measure(orientation, natural if for_size < 0 else min(for_size, natural))

    def do_size_allocate(self, width, height, baseline):
        self.child.allocate(width, height, baseline, None)

    def do_dispose(self):
        if self.child is not None:
            self.child.unparent()
            self.child = None


HUES = 8   # colours group members' names come in (look.py's .hue-N)


def reaction_counts(text: str) -> list[tuple[str, int]]:
    """A message's reactions as the daemon says them ("👍 2 ❤️") -> [(emoji, how many)]."""
    out: list[list] = []
    for word in text.split():
        if word.isdigit() and out:
            out[-1][1] = int(word)
        else:
            out.append([word, 1])
    return [(emoji, count) for emoji, count in out]


def counted(n) -> str:
    """A count as a glance takes it: 950, 1.2K, 34K, 1.5M (a string given is kept as it is)."""
    if not isinstance(n, int):
        return str(n)
    for size, unit in ((1_000_000, "M"), (1_000, "K")):
        if n >= size:
            short = f"{n / size:.1f}".removesuffix(".0") if n < size * 10 else str(n // size)
            return short + unit
    return str(n)


class Bubble:
    """One message: `widget` is its row (the bubble, and beside it the three buttons that
    show while the pointer is on the row: answer it, react to it, its menu)."""

    def __init__(self, message: dict, group: bool, run: bool, chars: int, on_media, on_reply=None, on_react=None,
                 on_menu=None, on_play=None, on_mention=None, on_view=None, on_vote=None, on_press=None,
                 on_reacted=None):
        mine = message["me"]
        self.message, self.run, self.on_view = message, run, on_view
        self.clip = self.clip_media = self.moving = self.fetched = None  # a GIF's, a sticker's motion
        self.play_button = self.progress = None  # a voice note's, a song's
        self.picture = self.photo = self.poll = self.card = None
        self.members: list | None = None  # an album's photos, this one first, drawn here as a grid
        self.head: "Bubble | None" = None  # the bubble this one's photo is drawn in (an album's first)
        self.grid = self.more = None
        self.choices = self.menu_head = None
        self.picture_after = None  # what its photo came after in its own bubble (to put it back)
        if message.get("kind") == "notice":
            # a line about the chat (a setting changed): quiet, in the middle, nobody's bubble
            self.widget = box(False, "msg", "notice", halign=Gtk.Align.CENTER)
            self.bubble = box(False, "notice-line")
            self.text = label(message.get("text", ""), "text", xalign=0.5, wrap=True, justify=Gtk.Justification.CENTER,
                              max_width_chars=chars)
            self.stamp = label("", "stamp", visible=False)
            self.bubble.append(self.text)
            self.widget.append(self.bubble)
            self.bubble.set_tooltip_text(time.strftime("%H:%M", time.localtime(message["ts"])))
            self.row, self.holder = self.widget, self.bubble
            return
        self.widget = box(False, "msg", "run" if run else "first", halign=Gtk.Align.END if mine else Gtk.Align.START)
        self.row = self.widget  # (the row itself: `widget` can become what it arrives in, thread.place)
        self.bubble = box(True, "bubble", "mine" if mine else "theirs")
        if message.get("kind") == "deleted":  # (deleted for everyone: nothing left to answer)
            self.bubble.add_css_class("deleted")
            on_reply = on_react = None
        elif message["id"].startswith(("call-", "sending-")):  # (a call's line, or yours not sent
            on_reply = on_react = None                         # yet: nothing WhatsApp knows of to answer)
        # its menu, the one way to it from anywhere: a right click on it (or a long press), its
        # ⋯, and its React button (the reactions alone); the reactions go over the rest
        head = (lambda close: on_react(self, close)) if on_react is not None else None
        choices = (lambda: on_menu(self)) if on_menu is not None else (lambda: [])
        self.choices = choices if on_menu is not None else None
        self.menu_head = head
        acts = box(False, "acts", valign=Gtk.Align.CENTER)
        for glyph, tip, call in ((GLYPH_REPLY, "Reply", on_reply and (lambda _b: on_reply(self))),
                                 (GLYPH_REACT, "React", head and (lambda _b: menu.over(self.holder, lambda: [], head, held=self.row))),
                                 (GLYPH_MORE, "More", on_menu and (lambda b: menu.under(b, choices, head, held=self.row)))):
            if call is not None:
                button = Gtk.Button(label=glyph, css_classes=["icon"], tooltip_text=tip, focusable=False)
                button.connect("clicked", call)
                acts.append(button)
        self.holder = Snug(self.bubble)  # (see Snug; it matters under a picture or a wide card)
        if on_menu is not None:
            menu.attach(self.holder, choices, head, held=self.row)
        sender_name = message.get("name") or message.get("sender", "").split("@")[0]
        hue = f"hue-{zlib.crc32(message.get('sender', '').encode()) % HUES}"
        if group and not mine:
            # who said it: their face beside the first of theirs in a row, and room for it after
            if run:
                self.widget.append(Gtk.Box(css_classes=["face-room"]))
            else:
                face = Avatar(FACE, css_classes=["face", hue], valign=Gtk.Align.START)
                face.set(sender_name, message.get("avatar", ""))
                self.widget.append(face)
        side = self.holder
        if message.get("buttons"):  # a bot's buttons, under it, as wide as it is
            side = box(True, "with-keys", spacing=4)
            side.append(self.holder)
            side.append(self.keys(message["buttons"], on_press))
        for part in ((acts, side) if mine else (side, acts)):
            self.widget.append(part)
        kind, text = message.get("kind", "text"), message.get("text", "")
        # who said it and what it answers, above it; over a sticker or big emoji (no bubble
        # behind them) in a small bubble of their own, so they don't float loose
        lead = self.bubble
        if (group and not mine and not run or message.get("quoted")) and (kind == "sticker" or kind == "text" and big(text)):
            lead = box(True, "lead", halign=Gtk.Align.START)
            self.bubble.append(lead)
        if group and not mine and not run:
            lead.append(label(sender_name, "who", hue))
        if message.get("quoted"):
            lead.append(label(" ".join(message["quoted"].split()), "quote", ellipsize=Pango.EllipsizeMode.END,
                              max_width_chars=chars))
        across = 300 if chars >= 48 else 240
        if kind in PICTURES:
            self.show_picture(message, across, on_media)
        elif kind == "poll" and message.get("options"):
            vote = (lambda names: on_vote(self, names)) if on_vote is not None else None
            self.poll = PollView(message, chars, vote)
            self.bubble.append(self.poll)
            text = ""
        elif kind == "location" and (message.get("latitude") or message.get("longitude") or message.get("title")):
            self.card = cards.place(message, across)
            text = ""
        elif kind == "contact" and (message.get("people") or message.get("title")):
            self.card = cards.contact(message, on_mention)
            text = ""
        elif kind == "document":
            self.card = cards.document(message, across, lambda: on_media and on_media(self))
            # "Document: its caption" (or its name, which the card says already)
            said = text.split(": ", 1)[1] if ": " in text else ""
            text = "" if said == message.get("title") else said
        elif kind == "text" and message.get("title"):
            self.card = cards.link(message, chars, across)
        if self.card is not None:
            self.bubble.append(self.card)
        line = box(False)
        if kind in ("voice", "audio") and on_play:
            # played here: a button, how far it is, and how long (once it's known)
            self.play_button = Gtk.Button(label=GLYPH_PLAY, css_classes=["icon", "play"], valign=Gtk.Align.CENTER,
                                          focusable=False, tooltip_text="Play")
            self.play_button.connect("clicked", lambda _b: on_play(self))
            self.progress = Played(valign=Gtk.Align.CENTER)
            line.append(self.play_button)
            line.append(self.progress)
            text = length(message["seconds"]) if message.get("seconds") else ""
        elif kind != "text" and self.picture is None and self.poll is None and self.card is None:
            line.append(label(KIND_GLYPHS.get(kind, ""), "glyph", "kind", valign=Gtk.Align.START))
            if kind in ("image", "sticker", "video", "voice", "audio", "document") and on_media:
                self.bubble.set_cursor(Gdk.Cursor.new_from_name("pointer"))
                click = Gtk.GestureClick()
                click.connect("released", lambda *_: on_media(self))
                self.bubble.add_controller(click)
        if self.picture is not None:
            # "Photo: the caption" -> the caption, as wide as the picture
            text = text.split(": ", 1)[1] if ": " in text else ""
            chars = 1
        elif self.card is not None and self.card.has_css_class("wide"):
            chars = 1  # (the words as wide as the link's picture)
        self.text = Gtk.Label(css_classes=["text"], xalign=0, wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR,
                              max_width_chars=chars, hexpand=True, visible=bool(text))
        if chars == 1:
            # Under a picture or a wide card the words ask for no width of their own (the
            # picture sets the bubble's), then fill the line they're given: the line says it
            # doesn't expand, so their filling never reaches up to widen the bubble.
            line.set_hexpand(False)
        self.text.set_markup(markup(text, message.get("mentions", ())))
        self.text.connect("activate-link", self.on_link, on_mention)
        if kind == "text" and big(text):
            self.bubble.add_css_class("big")
        line.append(self.text)
        if self.poll is not None:
            line.append(self.poll.total)
        # (under a card or a poll with no words beside it: still at the right)
        self.stamp = label("", "stamp", "num", valign=Gtk.Align.END, xalign=1, hexpand=not text and self.poll is None)
        line.append(self.stamp)
        self.bubble.append(line)
        code = one_time_code(text) if kind == "text" and not mine and text else None
        if code:
            # a one-time code: copied with one click
            copy = Gtk.Button(label=f"Copy {code}", css_classes=["pill", "code"], halign=Gtk.Align.START,
                              focusable=False, tooltip_text="Copy the code")
            copy.connect("clicked", lambda b: (b.get_clipboard().set(code), b.set_label("Copied")))
            self.bubble.append(copy)
        if message.get("reactions"):
            self.bubble.append(self.reactions(message, on_reacted if on_react is not None else None))
        self.set_status(message.get("status", SENT))

    def reactions(self, message: dict, on_reacted) -> Gtk.Widget:
        """Its reactions, a pill each (how many, past one); yours tinted. A click on yours
        takes it back, on another answers with that one too: on_reacted(self, emoji or "")."""
        row = box(False, "reacts", spacing=4, halign=Gtk.Align.START)
        mine = emoji_style(message.get("reacted", ""))
        counts: dict[str, int] = {}  # ("❤" and "❤️" are one: counted together)
        for emoji, count in reaction_counts(message["reactions"]):
            counts[emoji_style(emoji)] = counts.get(emoji_style(emoji), 0) + count
        for emoji, count in counts.items():
            ours = emoji == mine
            pill = Gtk.Button(label=f"{emoji} {count}" if count > 1 else emoji, css_classes=["react", "num"],
                              focusable=False, sensitive=on_reacted is not None,
                              tooltip_text="Take yours back" if ours else f"React {emoji}")
            if ours:
                pill.add_css_class("mine")
            if on_reacted is not None:
                pill.connect("clicked", lambda _b, e=("" if ours else emoji): on_reacted(self, e))
            row.append(pill)
        return row

    def keys(self, rows, on_press) -> Gtk.Widget:
        """A bot's buttons, rows of (label, url): a url opens in the browser; any other is
        on_press(self, row, column) (the bot answers it)."""
        grid = box(True, "keys", spacing=4)
        for r, row in enumerate(rows):
            line = box(False, homogeneous=True, spacing=4)
            for c, (name, url) in enumerate(row):
                key = Gtk.Button(label=name, css_classes=["pill", "large", "key"], focusable=False,
                                 tooltip_text=url or None)
                key.get_child().set_ellipsize(Pango.EllipsizeMode.END)
                if url:
                    key.connect("clicked", lambda _b, url=url: Gtk.UriLauncher.new(url).launch(None, None, None))
                elif on_press is not None:
                    key.connect("clicked", lambda _b, r=r, c=c: on_press(self, r, c))
                else:
                    key.set_sensitive(False)
                line.append(key)
            grid.append(line)
        return grid

    def on_link(self, _label, uri: str, on_mention) -> bool:
        """A name it mentions was clicked: on_mention(id, name); a web link opens as usual."""
        if not uri.startswith("mention:"):
            return False
        i = int(uri.split(":", 1)[1])
        ids, names = self.message.get("mention_ids", []), self.message.get("mentions", [])
        if on_mention is not None and i < len(ids) and ids[i]:
            on_mention(ids[i], names[i])
        return True

    def show_picture(self, message: dict, across: int, on_media) -> None:
        """A photo, a video or a sticker, in a place its own shape: the preview that came
        with it until it is here. A click opens it in the viewer (a sticker: nothing). A
        video says how long it is, and until it is here how big; a GIF says so until it
        moves."""
        kind, media = message["kind"], message.get("media", "")
        sticker, gif = kind == "sticker", bool(message.get("gif"))
        sw, sh = message.get("width", 0), message.get("height", 0)
        if sticker:  # (its own shape, within a square)
            fit = STICKER / max(sw, sh) if sw > 0 and sh > 0 else 1
            w, h = (round(sw * fit), round(sh * fit)) if sw > 0 and sh > 0 else (STICKER, STICKER)
        else:
            w, h = place(sw, sh, across)
        self.place = (w, h)
        thumb = message.get("thumb", "")
        self.photo = Photo(preview(thumb) if thumb else None, w, h, fit=sticker, halign=Gtk.Align.START)
        if media and sticker and message.get("animated"):
            self.moving = Moving(self.photo)
            self.moving.load(media)
        elif media and kind != "video":
            self.photo.load(media)
        elif message.get("poster"):  # a fetched video's first frame
            self.photo.load(message["poster"])
        picture = self.clip = Gtk.Overlay(child=self.photo, halign=Gtk.Align.START)
        self.fetched = label("", "playmark", "fetched", xalign=0.5, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER,
                             can_target=False, visible=False)
        if kind == "video" and not gif:  # (its preview, a mark saying it plays, how long)
            self.playmark = label(GLYPH_PLAY, "playmark", xalign=0.5, halign=Gtk.Align.CENTER,
                                  valign=Gtk.Align.CENTER, can_target=False)
            picture.add_overlay(self.playmark)
            said = [length(message["seconds"])] if message.get("seconds") else []
            if not media and message.get("size"):
                said.append(size_text(message["size"]))
            if said:
                picture.add_overlay(label(" · ".join(said), "badge", halign=Gtk.Align.START,
                                          valign=Gtk.Align.END, can_target=False))
        if gif:
            self.gif_badge = label("GIF", "badge", halign=Gtk.Align.START, valign=Gtk.Align.END, can_target=False)
            picture.add_overlay(self.gif_badge)
        picture.add_overlay(self.fetched)
        picture.add_css_class("shot")
        if sticker:
            self.bubble.add_css_class("sticker")
        else:
            picture.set_cursor(Gdk.Cursor.new_from_name("pointer"))
            click = Gtk.GestureClick()
            click.connect("released", lambda *_a: self.on_view(self) if self.on_view else on_media and on_media(self))
            picture.add_controller(click)
        self.picture = picture
        self.bubble.append(picture)
        if self.choices is not None:  # (its own menu, wherever its picture is drawn: an album's grid)
            menu.attach(picture, self.choices, self.menu_head, held=self.row)

    # ── an album: photos sent together, in the first one's bubble as a grid ──

    def groups(self) -> bool:
        """Its photo can go in an album's grid: a plain photo or video, nothing of its own
        to show beside it (no caption, no reactions; not deleted). One with any is a bubble
        of its own, as WhatsApp shows it."""
        message = self.message
        return (self.picture is not None and message.get("kind") in ("image", "video") and not message.get("gif")
                and not message.get("reactions")
                and message.get("text", "") in ("", "Photo", "Video") and not message["id"].startswith("sending-"))

    def join(self, member: "Bubble") -> None:
        """`member` (a photo of the same album, after this one) drawn in this bubble's grid."""
        if self.members is None:
            self.members = [self]
            self.grid = Gtk.Grid(row_spacing=ALBUM_GAP, column_spacing=ALBUM_GAP, css_classes=["album"],
                                 halign=Gtk.Align.START)
            self.picture_after = self.picture.get_prev_sibling()
            self.bubble.insert_child_after(self.grid, self.picture)
            self.bubble.remove(self.picture)
        member.picture_after = member.picture.get_prev_sibling()
        member.bubble.remove(member.picture)
        member.head = self
        self.members.append(member)
        self.lay_out()

    def scatter(self) -> list:
        """The grid undone: each photo back in its own bubble, its own size (the album is
        about to change); the others, in order (their rows aren't in the list yet)."""
        if self.members is None:
            return []
        if self.more is not None and self.more.get_parent() is not None:
            self.more.get_parent().remove_overlay(self.more)
        self.more = None
        for member in self.members:
            if member.picture.get_parent() is self.grid:
                self.grid.remove(member.picture)
            member.photo.size = member.place
            member.photo.queue_resize()
            member.picture.set_halign(Gtk.Align.START)
            member.bubble.insert_child_after(member.picture, member.picture_after)
            member.head = None
        self.bubble.remove(self.grid)
        rest, self.members, self.grid = self.members[1:], None, None
        return rest

    def lay_out(self) -> None:
        """The grid as its members are now: 2 side by side; 3 as one wide over two; 4 or more
        as two by two, the last saying how many more there are."""
        while child := self.grid.get_first_child():
            self.grid.remove(child)
        if self.more is not None and self.more.get_parent() is not None:
            self.more.get_parent().remove_overlay(self.more)
        shown = self.members[:4]
        across = self.place[0]
        half = (across - ALBUM_GAP) // 2
        spots = {2: [(0, 0, 1, half, round(half * 1.3)), (1, 0, 1, half, round(half * 1.3))],
                 3: [(0, 0, 2, across, half), (0, 1, 1, half, half), (1, 1, 1, half, half)]}.get(
                     len(shown), [(i % 2, i // 2, 1, half, half) for i in range(4)])
        for member, (x, y, wide, w, h) in zip(shown, spots):
            member.photo.size = (w, h)
            member.photo.queue_resize()
            member.picture.set_halign(Gtk.Align.FILL)
            self.grid.attach(member.picture, x, y, wide, 1)
        if len(self.members) > 4:
            self.more = label(f"+{len(self.members) - 4}", "album-more", xalign=0.5, can_target=False)
            shown[-1].picture.add_overlay(self.more)

    def show_progress(self, fraction: float | None) -> None:
        """So much of its file has come (None: nothing coming)."""
        if self.fetched is None:
            return
        self.fetched.set_visible(fraction is not None)
        if fraction is not None:
            self.fetched.set_label(f"{round(fraction * 100)}%")

    # ── in motion: a GIF, a moving sticker (the conversation says when) ──

    def can_move(self) -> bool:
        return bool(self.message.get("media")) and (self.moving is not None or bool(self.message.get("gif")))

    def move(self, moving: bool) -> None:
        """Move (a GIF plays, silent and looping; a sticker steps through its frames), or
        hold still."""
        if self.moving is not None:
            self.moving.move(moving)
            return
        if not self.message.get("gif") or not self.message.get("media"):
            return
        if moving and self.clip_media is None:
            media = PLAYERS.take(self.message["media"], loop=True, muted=True)
            shown = Gtk.Picture(paintable=media, content_fit=Gtk.ContentFit.COVER, can_shrink=True,
                                width_request=self.place[0], height_request=self.place[1], can_target=False)
            self.clip.add_overlay(shown)
            self.clip_media, self.clip_shown = media, shown
        if self.clip_media is not None:
            self.clip_media.set_playing(moving)
        self.gif_badge.set_visible(not moving)

    def release(self) -> None:
        """Let go of what made it move (a GIF's player), until it moves again."""
        if self.moving is not None:
            self.moving.move(False)
        if self.clip_media is not None:
            self.clip_shown.set_paintable(None)
            self.clip.remove_overlay(self.clip_shown)
            PLAYERS.give(self.clip_media)
            self.clip_media = self.clip_shown = None
            self.gif_badge.set_visible(True)

    def needs_fetching(self) -> bool:
        """A photo or a sticker that isn't here yet: worth fetching as soon as it shows."""
        return self.photo is not None and not self.message.get("media") \
            and (self.message.get("kind") in ("image", "sticker") or bool(self.message.get("gif")))

    def show_playing(self, playing: bool, at: float = 0.0, of: float = 0.0) -> None:
        """A voice note's button and bar: playing or not, `at` of `of` seconds."""
        if self.play_button is None:
            return
        self.play_button.set_label(GLYPH_PAUSE if playing else GLYPH_PLAY)
        self.play_button.set_tooltip_text("Pause" if playing else "Play")
        self.progress.set_fraction(min(1.0, at / of) if of > 0 else 0.0)
        if of > 0:
            left = of - at if playing or at > 0 else of
            self.text.set_label(f"{int(left) // 60}:{int(left) % 60:02}")
            self.text.set_visible(True)

    def set_status(self, status: int) -> None:
        self.message["status"] = status
        at = time.strftime("%H:%M", time.localtime(self.message["ts"]))
        if self.message.get("edited"):
            at = f"edited {at}"
        if self.message.get("starred"):
            at = f"\u2605 {at}"  # (starred)
        if self.message.get("views"):  # (a channel's post: how many have seen it)
            at = f"{GLYPH_SEEN} {counted(self.message['views'])}  {at}"
        for cls in ("read", "failed"):
            self.stamp.remove_css_class(cls)
        if not self.message["me"]:
            self.stamp.set_label(at)
            return
        glyph = {SENDING: GLYPH_SENDING, SENT: GLYPH_SENT, DELIVERED: GLYPH_DELIVERED, READ: GLYPH_DELIVERED,
                 FAILED: GLYPH_FAILED}.get(status, GLYPH_SENT)
        self.stamp.set_label(f"{at} {glyph}")
        if status == READ:
            self.stamp.add_css_class("read")
        elif status == FAILED:
            self.stamp.add_css_class("failed")
            self.stamp.set_tooltip_text("Not sent")
