"""FindBar: searching one conversation's messages, above it. What's typed is asked of the
daemon (Search) once typing pauses; the matches show newest first, each with its day and
the words around the match; a click (or Enter on the first) goes to that message."""

import time

from gi.repository import GLib, Gtk, Pango

from mars_shell.shared.rows import box, label

from ..look import GLYPH_CLOSE, day_name

WAIT_MS = 250   # after the last key
MOST = 60       # matches asked for
AROUND = 40     # characters shown before a match


def excerpt(text: str, query: str) -> str:
    """The text around the first match, as markup, the match in bold."""
    flat = " ".join(text.split())
    at = flat.lower().find(query.lower())
    if at < 0:
        return GLib.markup_escape_text(flat[:120])
    start = max(0, at - AROUND)
    before = ("…" if start else "") + flat[start:at]
    match, after = flat[at:at + len(query)], flat[at + len(query):at + len(query) + 120]
    return f"{GLib.markup_escape_text(before)}<b>{GLib.markup_escape_text(match)}</b>{GLib.markup_escape_text(after)}"


class FindBar(Gtk.Box):
    """on_go(message) goes to a match; on_close() when it's put away."""

    def __init__(self, on_go, on_close):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["finding"], visible=False)
        self.on_go, self.on_close = on_go, on_close
        self.service = self.chat_id = None
        self.timer = 0
        self.asking = 0
        top = box(False)
        self.entry = Gtk.SearchEntry(css_classes=["search-field"], placeholder_text="Search this chat",
                                     hexpand=True)
        self.entry.connect("search-changed", lambda _e: self.ask_soon())
        self.entry.connect("activate", lambda _e: self.go_first())
        self.entry.connect("stop-search", lambda _e: self.on_close())
        top.append(self.entry)
        self.count = label("", "count-of", "num", valign=Gtk.Align.CENTER)
        top.append(self.count)
        close = Gtk.Button(label=GLYPH_CLOSE, css_classes=["icon"], tooltip_text="Close (Escape)", focusable=False,
                           valign=Gtk.Align.CENTER)
        close.connect("clicked", lambda _b: self.on_close())
        top.append(close)
        self.append(top)
        self.list = Gtk.ListBox(css_classes=["rows", "found"], selection_mode=Gtk.SelectionMode.NONE,
                                activate_on_single_click=True)
        self.list.connect("row-activated", lambda _l, row: self.on_go(row.message))
        self.scroller = Gtk.ScrolledWindow(child=self.list, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                           propagate_natural_height=True, max_content_height=260, visible=False)
        self.append(self.scroller)

    def open(self, service, chat_id: str) -> None:
        if (service, chat_id) != (self.service, self.chat_id):
            self.entry.set_text("")
            self.show([])
        self.service, self.chat_id = service, chat_id
        self.set_visible(True)
        self.entry.grab_focus()

    def ask_soon(self) -> None:
        if self.timer:
            GLib.source_remove(self.timer)
        self.timer = GLib.timeout_add(WAIT_MS, self.ask)

    def ask(self) -> bool:
        self.timer = 0
        query = self.entry.get_text().strip()
        self.asking += 1
        asking = self.asking
        if not query or self.service is None:
            self.show([])
            return GLib.SOURCE_REMOVE

        def got(rows) -> None:
            if asking == self.asking:
                self.show([message for _chat, message in rows or []], query)
        self.service.search(self.chat_id, query, MOST, got)
        return GLib.SOURCE_REMOVE

    def show(self, messages: list[dict], query: str = "") -> None:
        while row := self.list.get_row_at_index(0):
            self.list.remove(row)
        for message in messages:
            row = Gtk.ListBoxRow()
            row.message = message
            line = box(False, "hit")
            when = message.get("ts", 0)
            day = day_name(when)
            line.append(label(f"{day} {time.strftime('%H:%M', time.localtime(when))}", "when", "num",
                              valign=Gtk.Align.START))
            words = label("", "words", xalign=0, hexpand=True, ellipsize=Pango.EllipsizeMode.END, lines=2,
                          wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR)
            who = "You: " if message.get("me") else (f"{message['name']}: " if message.get("name") else "")
            words.set_markup(GLib.markup_escape_text(who) + excerpt(message.get("text", ""), query))
            line.append(words)
            row.set_child(line)
            self.list.append(row)
        self.scroller.set_visible(bool(messages))
        typed = bool(self.entry.get_text().strip())
        self.count.set_label("" if not typed else f"{len(messages)}{'+' if len(messages) >= MOST else ''} found"
                             if messages else "Nothing found")

    def go_first(self) -> None:
        row = self.list.get_row_at_index(0)
        if row is not None:
            self.on_go(row.message)
