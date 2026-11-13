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

from .look import GLYPH_MUTED, GLYPH_PIN, when

END = Pango.EllipsizeMode.END
AVATAR = 38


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
        now = int(time.time())
        out += [("Mute for 8 hours", lambda: service.mute_chat(chat_id, now + 8 * 3600, failed=failed)),
                ("Mute for a week", lambda: service.mute_chat(chat_id, now + 7 * 86400, failed=failed)),
                ("Mute always", lambda: service.mute_chat(chat_id, -1, failed=failed))]
    out.append(None)
    if chat.get("unread") or chat.get("marked"):
        out.append(("Mark as read", lambda: service.mark_read(chat_id)))
    else:
        out.append(("Mark as unread", lambda: service.mark_unread(chat_id, failed=failed)))
    out.append(("Unarchive" if chat.get("archived") else "Archive",
                lambda: service.archive(chat_id, not chat.get("archived"), failed=failed)))
    return out


class ChatRow:
    def __init__(self, chat: dict, on_click, on_menu=None):
        self.widget = box(False, "chat")
        self.avatar = Avatar(AVATAR)
        self.widget.append(self.avatar)
        text = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        # max_width_chars=1: they ask for no width of their own (a long line mustn't widen
        # the card) and take what the row has
        self.name = label("", "name", ellipsize=END, max_width_chars=1, hexpand=True)
        self.last = label("", "sub", ellipsize=END, max_width_chars=1, hexpand=True)
        text.append(self.name)
        text.append(self.last)
        self.widget.append(text)
        side = box(True, "tail", valign=Gtk.Align.CENTER, spacing=3)
        self.when = label("", "when", "num", xalign=1)
        self.count = label("", "count", "num", halign=Gtk.Align.END)
        self.at = label("@", "count", "at", halign=Gtk.Align.END, visible=False)
        self.muted = label(GLYPH_MUTED, "glyph", "muted", halign=Gtk.Align.END, visible=False)
        self.pin = label(GLYPH_PIN, "glyph", "pin", halign=Gtk.Align.END, visible=False)
        marks = box(False, halign=Gtk.Align.END, spacing=4)
        marks.append(self.pin)
        marks.append(self.muted)
        marks.append(self.at)
        marks.append(self.count)
        side.append(self.when)
        side.append(marks)
        self.widget.append(side)
        click = Gtk.GestureClick()
        click.connect("released", lambda *_: on_click(self.chat))
        self.widget.add_controller(click)
        if on_menu is not None:
            menu.attach(self.widget, lambda: on_menu(self.chat))
        self.fill(chat)

    def fill(self, chat: dict) -> None:
        self.chat = chat
        self.avatar.set(chat["name"], chat.get("picture", ""))
        self.name.set_label(chat["name"])
        self.last.set_label(" ".join((chat.get("last") or chat.get("about", "")).split()))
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

    def __init__(self, on_pick, limit: int = 0, on_menu=None, pinned_first: bool = True, **kw):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, **kw)
        self.on_pick, self.limit, self.on_menu, self.pinned_first = on_pick, limit, on_menu, pinned_first
        self.rows: dict[tuple, ChatRow] = {}
        self.chosen = None

    def show(self, chats: list[dict]) -> None:
        self.clear()
        for chat in chats[:self.limit or None]:
            row = self.rows[key(chat)] = ChatRow(chat, self.on_pick, self.on_menu)
            self.append(row.widget)
        self.choose(self.chosen)

    def pinned(self, chat: dict) -> bool:
        return self.pinned_first and bool(chat.get("pinned"))

    def update(self, chat: dict) -> bool:
        """This chat changed: its row, moved to where its time puts it (pinned ones stay
        where they are, at the top). False when the list must be asked for again instead
        (a chat pinned or unpinned)."""
        row = self.rows.get(key(chat))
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
            row = self.rows[key(chat)] = ChatRow(chat, self.on_pick, self.on_menu)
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
