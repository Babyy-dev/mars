"""What a conversation shows besides its messages: where a message is being forwarded to
(ForwardPicker), and who is there (About: "typing…", "online", "last seen 21:40")."""

import time

from gi.repository import GLib, Gtk

from mars_shell.shared.rows import box, label

from ..chats import ChatList
from ..look import GLYPH_CLOSE, days_ago

SEARCH_MS = 180
FOUND = 60           # chats (or people) offered at most: the list scrolls
SHOWN_ROWS = 5.5     # rows seen at once (half of the next one: there's more)
ROW = 64             # px, a chat's row (look.py: .chat min-height)
ACTIVITY_S = 25      # "typing…" nobody took back is taken back after this long


class ForwardPicker(Gtk.Box):
    """Pick the chat a message goes on to: the recent ones, narrowed by what is typed.
    ask(service, on_pick) shows it; on_pick(chat) once one is clicked."""

    def __init__(self, rows: int = FOUND):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["forwarding"], visible=False)
        self.rows, self.service, self.on_pick, self.timer, self.asking = rows, None, None, 0, 0
        self.people_only = False
        head = box(False)
        self.title = label("Forward to", "sub", hexpand=True)
        head.append(self.title)
        close = Gtk.Button(label=GLYPH_CLOSE, css_classes=["icon"], tooltip_text="Don't forward it")
        close.connect("clicked", lambda _b: self.close())
        head.append(close)
        self.append(head)
        self.search = Gtk.SearchEntry(css_classes=["search-field"], placeholder_text="Search")
        self.search.connect("search-changed", self.on_search)
        self.append(self.search)
        self.chats = ChatList(self.picked, limit=rows)
        self.scroller = Gtk.ScrolledWindow(child=self.chats, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                           propagate_natural_height=True, max_content_height=round(ROW * SHOWN_ROWS))
        self.append(self.scroller)

    def ask(self, service, on_pick, title: str = "Forward to", people_only: bool = False) -> None:
        self.service, self.on_pick = service, on_pick
        self.title.set_label(title)
        self.people_only = people_only
        self.search.set_text("")
        self.set_visible(True)
        self.load()
        self.search.grab_focus()

    def close(self) -> bool:
        """Put it away. False if it wasn't up."""
        was = self.get_visible()
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0
        self.set_visible(False)
        self.chats.clear()
        self.service = self.on_pick = None
        self.asking += 1
        return was

    def load(self) -> bool:
        self.timer = 0
        if self.service is None:
            return GLib.SOURCE_REMOVE
        self.asking += 1
        asking, service = self.asking, self.service

        def got(rows: list[dict]) -> None:
            if asking == self.asking:
                self.scroller.get_vadjustment().set_value(0)
                self.chats.show([dict(row, service=service.name) for row in rows
                                 if not (self.people_only and row.get("group"))])
        service.chats(got, limit=self.rows, search=self.search.get_text().strip())
        return GLib.SOURCE_REMOVE

    def on_search(self, _entry) -> None:
        if self.timer:
            GLib.source_remove(self.timer)
        self.timer = GLib.timeout_add(SEARCH_MS, self.load)

    def picked(self, chat: dict) -> None:
        on_pick = self.on_pick
        self.close()
        if on_pick:
            on_pick(chat)


def last_seen(t: int) -> str:
    at = time.strftime("%H:%M", time.localtime(t))
    days = days_ago(t)
    if days <= 0:
        return f"last seen {at}"
    if days == 1:
        return f"last seen yesterday {at}"
    return "last seen " + time.strftime("%-d %b", time.localtime(t))


class About:
    """Who is there in the open chat, as one line: someone typing or recording (that first),
    else whether its person is online or when they last were. changed(text) as it changes;
    "" for nothing to say."""

    def __init__(self, changed):
        self.changed = changed
        self.doing: dict[str, tuple[str, int]] = {}  # who -> (what, the timer that takes it back)
        self.presence = ""
        self.group = False

    def reset(self, group: bool = False) -> None:
        for _what, timer in self.doing.values():
            GLib.source_remove(timer)
        self.doing, self.presence, self.group = {}, "", group
        self.changed("")

    def activity(self, who: str, what: str) -> None:
        old = self.doing.pop(who, None)
        if old:
            GLib.source_remove(old[1])
        if what:
            def lapse() -> bool:
                self.doing.pop(who, None)
                self.changed(self.text())
                return GLib.SOURCE_REMOVE
            self.doing[who] = (what, GLib.timeout_add_seconds(ACTIVITY_S, lapse))
        self.changed(self.text())

    def said(self, who: str) -> None:
        """A message came from them: whatever they were doing, they have done it."""
        if who in self.doing:
            self.activity(who, "")
        elif len(self.doing) == 1:
            self.activity(next(iter(self.doing)), "")

    def seen(self, online: bool, at: int) -> None:
        self.presence = "online" if online else (last_seen(at) if at else "")
        self.changed(self.text())

    def text(self) -> str:
        if not self.doing:
            return self.presence
        who, (what, _timer) = next(iter(self.doing.items()))
        doing = "recording a voice message…" if what == "recording" else "typing…"
        return f"{who} is {doing}" if self.group and who else doing
