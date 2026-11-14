"""ChatList: chats as rows (picture, name, last line, time, how many unread, pinned or
muted, "@" for one that names you), the same in the peek panel and the Inbox window. It shows what it's given (show()),
and changes one row in place when its chat does (update()): a new message moves it up to
the first chat that isn't pinned. A right click on a row offers what can be done to the
chat (pin, mute, archive, mark unread: choices())."""

import time

from gi.repository import Gtk, Pango

from mars_shell.shared import menu

from mars_shell.shared.avatar import Avatar
from mars_shell.shared.rows import box, label

from .apps import app_of
from .look import GLYPH_MUTED, GLYPH_PIN, MUTE_FOR, plain, when

END = Pango.EllipsizeMode.END
AVATAR = 44


def key(chat: dict) -> tuple:
    return (chat["service"], chat["id"])


def choices(service, chat: dict, failed=None) -> list:
    """What can be done to a chat, as things stand with it now (a menu's choices)."""
    if service is None or not chat.get("ts"):
        return []  # (a person with no chat yet, a number typed in: nothing to do to it)
    chat_id, out = chat["id"], []
    if not chat.get("archived"):
        out.append(("Unpin" if chat.get("pinned") else "Pin",
                    lambda: service.pin(chat_id, not chat.get("pinned"), failed=failed)))
    if chat.get("muted"):
        out.append(("Unmute", lambda: service.mute_chat(chat_id, 0, failed=failed)))
    else:
        def mute(seconds: int) -> None:  # (-1: always)
            service.mute_chat(chat_id, -1 if seconds < 0 else int(time.time()) + seconds, failed=failed)
        out.append(("Mute…", ("Mute for", [(name, lambda s=seconds: mute(s)) for name, seconds in MUTE_FOR])))
    out.append(None)
    if chat.get("unread") or chat.get("marked"):
        out.append(("Mark as read", lambda: service.mark_read(chat_id)))
    else:
        out.append(("Mark as unread", lambda: service.mark_unread(chat_id, failed=failed)))
    out.append(("Unarchive" if chat.get("archived") else "Archive",
                lambda: service.archive(chat_id, not chat.get("archived"), failed=failed)))
    return out


def badged(avatar: Gtk.Widget) -> tuple[Gtk.Widget, Gtk.Box, Gtk.Label]:
    """A picture with its app's badge at the bottom right (shown where apps are mixed):
    (the whole, the badge, its glyph)."""
    over = Gtk.Overlay(child=avatar, valign=Gtk.Align.CENTER, css_classes=["app-badged"])
    badge = box(False, "app-badge", halign=Gtk.Align.END, valign=Gtk.Align.END, visible=False)
    glyph = label("", "app-glyph", xalign=0.5, hexpand=True)
    badge.append(glyph)
    over.add_overlay(badge)
    return over, badge, glyph


def show_badge(badge: Gtk.Box, glyph: Gtk.Label, service: str, shown: bool) -> None:
    app = app_of(service)
    glyph.set_label(app.glyph)
    badge.set_css_classes(["app-badge", app.css])
    badge.set_visible(shown)


class ChatRow:
    def __init__(self, chat: dict, on_click, on_menu=None, badge: bool = False, drafts: dict | None = None):
        self.widget = box(False, "chat")
        self.avatar = Avatar(AVATAR)
        self.badged, self.badge, self.badge_glyph = badged(self.avatar)
        self.show_badge = badge
        self.widget.append(self.badged)
        text = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        # max_width_chars=1: they ask for no width of their own (a long line mustn't widen
        # the card) and take what the row has
        self.name = label("", "name", ellipsize=END, max_width_chars=1, hexpand=True)
        self.last = label("", "sub", ellipsize=END, max_width_chars=1, hexpand=True)
        # what you began writing there and left: said in its place, after "Draft:"
        self.drafts = drafts if drafts is not None else {}
        self.draft_mark = label("Draft:", "sub", "draft", visible=False)
        line = box(False, spacing=4)
        line.append(self.draft_mark)
        line.append(self.last)
        text.append(self.name)
        text.append(line)
        self.widget.append(text)
        side = box(True, "tail", valign=Gtk.Align.CENTER, spacing=3)
        self.when = label("", "when", "num", xalign=1)
        self.count = label("", "count", "num", halign=Gtk.Align.END)
        self.at = label("@", "count", "at", halign=Gtk.Align.END, visible=False)
        self.muted = label(GLYPH_MUTED, "glyph", "muted", halign=Gtk.Align.END, visible=False)
        self.pin = label(GLYPH_PIN, "glyph", "pin", halign=Gtk.Align.END, visible=False)
        # (as tall as a count even when it holds none: the time stays level with the name,
        # with or without anything under it)
        marks = box(False, "marks", halign=Gtk.Align.END, spacing=4)
        for mark in (self.pin, self.muted, self.at, self.count):
            mark.set_valign(Gtk.Align.CENTER)  # (a dot stays round in that height)
            marks.append(mark)
        side.append(self.when)
        side.append(marks)
        self.widget.append(side)
        click = Gtk.GestureClick()
        click.connect("released", lambda *_: on_click(self.chat))
        self.widget.add_controller(click)
        if on_menu is not None:
            menu.attach(self.widget, lambda: on_menu(self.chat), held=self.widget)
        self.fill(chat)

    def fill(self, chat: dict) -> None:
        self.chat = chat
        self.avatar.set(chat["name"], chat.get("picture", ""))
        show_badge(self.badge, self.badge_glyph, chat.get("service", ""), self.show_badge)
        self.name.set_label(chat["name"])
        draft = self.drafts.get(key(chat), "").strip()
        self.draft_mark.set_visible(bool(draft))
        self.last.set_label(" ".join(draft.split()) if draft else plain(chat.get("last") or chat.get("about", "")))
        self.when.set_label(when(chat.get("ts", 0)))
        unread = chat.get("unread", 0)
        marked = bool(chat.get("marked")) and not unread  # (marked unread by hand: a dot)
        self.count.set_label("" if marked else str(unread) if unread < 1000 else "999+")
        self.count.set_visible(unread > 0 or marked)
        (self.count.add_css_class if marked else self.count.remove_css_class)("marked")
        self.muted.set_visible(bool(chat.get("muted")))
        self.pin.set_visible(bool(chat.get("pinned")))
        self.at.set_visible(bool(chat.get("mentioned")))
        (self.widget.add_css_class if unread or marked else self.widget.remove_css_class)("unread")
        (self.count.add_css_class if chat.get("muted") else self.count.remove_css_class)("quiet")


class ChatList(Gtk.Box):
    """on_pick(chat). limit: rows kept at most (the peek shows a few; 0 for all given).
    on_menu(chat): the choices a right click on its row offers (choices()). pinned_first:
    pinned chats stay at the top (False: newest first, whatever is pinned: the peek)."""

    def __init__(self, on_pick, limit: int = 0, on_menu=None, pinned_first: bool = True, badges: bool = False,
                 drafts: dict | None = None, **kw):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, **kw)
        self.on_pick, self.limit, self.on_menu, self.pinned_first = on_pick, limit, on_menu, pinned_first
        self.badges = badges  # each row's app badge (where apps are mixed)
        self.drafts = drafts  # (service name, chat id) -> what was left written there (Thread.drafts)
        self.sectioned = False
        self.rows: dict[tuple, ChatRow] = {}
        self.chosen = None

    def row(self, chat: dict) -> ChatRow:
        row = self.rows[key(chat)] = ChatRow(chat, self.on_pick, self.on_menu, badge=self.badges, drafts=self.drafts)
        return row

    def redraft(self, chat_key: tuple) -> None:
        """A chat's draft was left or taken up again: its row says so."""
        row = self.rows.get(chat_key)
        if row is not None:
            row.fill(row.chat)

    def show(self, chats: list) -> None:
        """The chats, in order; or [(heading, chats), ...]: under headings (For you's)."""
        self.clear()
        self.sectioned = bool(chats) and isinstance(chats[0], tuple)
        for heading, part in chats if self.sectioned else [("", chats)]:
            if heading and part:
                self.append(label(heading, "heading", "section", xalign=0))
            for chat in part[:self.limit or None]:
                self.append(self.row(chat).widget)
        self.choose(self.chosen)

    def pinned(self, chat: dict) -> bool:
        return self.pinned_first and bool(chat.get("pinned"))

    def update(self, chat: dict) -> bool:
        """This chat changed: its row, moved to where its time puts it (pinned ones stay
        where they are, at the top). False when the list must be asked for again instead
        (a chat pinned or unpinned)."""
        row = self.rows.get(key(chat))
        if self.sectioned:  # (where it goes depends on more than its time: asked for again)
            if row is not None:
                row.fill(chat)
            return False
        if bool(self.pinned(chat)) != bool(self.pinned(row.chat) if row else False):
            return False
        if row is not None and self.pinned(chat):
            row.fill(chat)
            return True
        if row is None:
            if self.limit and len(self.rows) >= self.limit:
                oldest = min(self.rows.values(), key=lambda r: r.chat.get("ts", 0))
                if oldest.chat.get("ts", 0) >= chat.get("ts", 0):
                    return True
                self.remove(oldest.widget)
                del self.rows[key(oldest.chat)]
            row = self.row(chat)
            self.prepend(row.widget)
        else:
            row.fill(chat)
        # newest first, below the pinned: after the last row that's pinned or newer
        before = None
        for other in self.rows.values():  # (in the order shown: the pinned came first)
            if other is row:
                continue
            if self.pinned(other.chat):
                if before is None or self.pinned(before.chat):
                    before = other  # the last of the pinned
            elif other.chat.get("ts", 0) > chat.get("ts", 0):
                if before is None or self.pinned(before.chat) or other.chat.get("ts", 0) < before.chat.get("ts", 0):
                    before = other  # the oldest of the newer
        self.reorder_child_after(row.widget, before.widget if before else None)
        if key(chat) == self.chosen:
            row.widget.add_css_class("chosen")
        return True

    def drop(self, service: str) -> None:
        """A service went away: its rows with it."""
        for k in [k for k in self.rows if k[0] == service]:
            self.remove(self.rows.pop(k).widget)

    def choose(self, chosen: tuple | None) -> None:
        """Mark the chat that's open (service, id); None for none."""
        self.chosen = chosen
        for k, row in self.rows.items():
            (row.widget.add_css_class if k == chosen else row.widget.remove_css_class)("chosen")

    def clear(self) -> None:
        while child := self.get_first_child():
            self.remove(child)
        self.rows = {}
