"""StarredPage: your starred messages, from every chat, the newest first: whose chat, when,
and the message's words. A click opens its chat at it."""

import time

from gi.repository import GLib, Gtk, Pango

from mars_shell.shared.rows import box, label

from ..look import KIND_GLYPHS, day_name

MOST = 200


class StarredPage(Gtk.Box):
    """on_go(service, chat_id, message) opens the chat at the message."""

    def __init__(self, on_go):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["starred-page"])
        self.on_go = on_go
        self.append(label("Starred messages", "title", xalign=0))
        self.list = Gtk.ListBox(css_classes=["rows", "found"], selection_mode=Gtk.SelectionMode.NONE,
                                activate_on_single_click=True, valign=Gtk.Align.START)
        self.list.connect("row-activated", lambda _l, row: self.on_go(row.service, row.chat_id, row.message))
        self.empty = label("Nothing starred yet. Star a message from its menu (…) and it's kept here.",
                           "sub", xalign=0.5, wrap=True, vexpand=True, valign=Gtk.Align.CENTER)
        scroller = Gtk.ScrolledWindow(child=self.list, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
        self.append(scroller)
        self.append(self.empty)
        self.names = {}

    def show_starred(self, services, names: dict) -> None:
        """Asks each service for its starred messages; `names` gives a chat id's title."""
        self.names = names
        self.asking = getattr(self, "asking", 0) + 1
        asking = self.asking
        while row := self.list.get_row_at_index(0):
            self.list.remove(row)
        self.empty.set_visible(False)
        for service in services:
            service.call("Starred", "(u)", (MOST,),
                         lambda rows, service=service: asking == self.asking and self.add(service, rows or []),
                         failed=lambda _why: None)

    def add(self, service, rows: list) -> None:
        for chat_id, message in rows:
            row = Gtk.ListBoxRow()
            row.service, row.chat_id, row.message = service, chat_id, message
            line = box(True, "hit")
            when = message.get("ts", 0)
            top = box(False)
            top.append(label(self.names.get(chat_id, chat_id.split("@")[0]), "chatname", xalign=0, hexpand=True,
                             ellipsize=Pango.EllipsizeMode.END))
            top.append(label(f"{day_name(when)} {time.strftime('%H:%M', time.localtime(when))}", "when", "num"))
            line.append(top)
            who = "You: " if message.get("me") else (f"{message['name']}: " if message.get("name") else "")
            kind = message.get("kind", "text")
            glyph = f"{KIND_GLYPHS[kind]} " if kind in KIND_GLYPHS and kind != "text" else ""
            words = label("", "words", xalign=0, ellipsize=Pango.EllipsizeMode.END, lines=2, wrap=True,
                          wrap_mode=Pango.WrapMode.WORD_CHAR)
            words.set_markup(GLib.markup_escape_text(who + glyph + " ".join(message.get("text", "").split())))
            line.append(words)
            row.set_child(line)
            self.list.append(row)
        self.empty.set_visible(self.list.get_row_at_index(0) is None)
