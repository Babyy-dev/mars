"""The inbox peek: the latest chats across every service, under the bar's inbox icon.
A chat opens in place: its last messages and a field to answer in (Enter sends), without
the full window. Opening one marks it read, as it does on the phone.

  mars-shell toggle inbox                    the chats
  mars-shell open inbox SERVICE CHAT         straight into that chat (a notification's click)

Closed, it holds nothing: the rows and the open conversation are dropped.
"""

from functools import partial

from gi.repository import Gtk

from mars_shell.panel import Panel
from mars_shell.shared.rows import Pages, box, label
from mars_shell.shared.window import popover

from .chats import ChatList, choices, key
from .client import CONNECTED, LOGGED_OUT, WAITING, Services
from .apps import CSS as APPS_CSS, attach
from .look import CSS as LOOK, GLYPH_INBOX
from .chat.reactions import pick_emoji
from .chat.thread import Thread

WIDTH = 380
SHOWN = 7             # chats in the peek
THREAD_HEIGHT = 420   # px, the open conversation

CSS = LOOK + APPS_CSS + """
.hero { margin: 4px 4px 10px 8px; }
.thread { min-height: %dpx; }
""" % THREAD_HEIGHT


class InboxPanel(Panel):
    name = "inbox"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.services = Services.shared()
        self.services.watch(self.on_change)
        self.wanted = None  # (service, chat) to open once its service is connected
        self.pending = 0  # chat lists still awaited
        self.listed: set[str] = set()  # the services whose chats are showing
        self.gathered: list[dict] = []
        self.asking = 0

    # ── building ──

    def build(self):
        outer = box(True, "glass", "padded", width_request=WIDTH)
        popover(self, outer, side="end")
        self.pages = Pages(outer, "Inbox", self.back)

        main = self.pages.page("main")
        hero = box(False, "hero")
        words = box(True, valign=Gtk.Align.CENTER, hexpand=True)
        words.append(label("Inbox", "headline"))
        self.summary = label("", "sub")
        words.append(self.summary)
        hero.append(words)
        full = Gtk.Button(label="Open Inbox", css_classes=["plain"], valign=Gtk.Align.CENTER)
        full.connect("clicked", lambda _b: self.open_window())
        hero.append(full)
        main.append(hero)
        self.chats = ChatList(self.pick, limit=SHOWN, pinned_first=False, badges=True,
                              on_menu=lambda chat: choices(self.services.get(chat["service"]), chat))
        main.append(self.chats)
        self.vacant = box(True, "vacant", valign=Gtk.Align.FILL)
        inner = box(True, vexpand=True, valign=Gtk.Align.CENTER, spacing=8)
        inner.append(label(GLYPH_INBOX, "glyph", "vacant", xalign=0.5))
        self.vacant_text = label("", "sub", xalign=0.5, justify=Gtk.Justification.CENTER)
        inner.append(self.vacant_text)
        self.vacant.append(inner)
        main.append(self.vacant)

        page = self.thread_page = self.pages.page("thread", "")
        self.thread = Thread(on_read=lambda service, chat: service.mark_read(chat["id"]),
                             pick_emoji=partial(pick_emoji, self.host), attach_button=False,
                             on_open=lambda chat: self.pick(chat, slide=False),
                             on_view=self.view,
                             css_classes=["thread"])
        page.append(self.thread)
        self.chats.drafts = self.thread.drafts  # (a chat left with something written: "Draft:" in its row)
        self.thread.on_draft = self.chats.redraft

    # ── open and close ──

    def show(self, args=()) -> None:
        """`open inbox SERVICE CHAT` goes to that chat, open already or not."""
        super().show(args)
        args = list(args)
        if len(args) >= 2:
            self.wanted = (args[0], args[1])
            self.go_wanted()

    def go_wanted(self) -> None:
        """Open the chat that was asked for, once its service is there to ask."""
        if self.wanted is None:
            return
        service = self.services.get(self.wanted[0])
        if service is None or service.state != CONNECTED:
            return
        chat_id, self.wanted = self.wanted[1], None
        service.chat(chat_id, lambda chat: chat and self.shown and self.pick(dict(chat, service=service.name), slide=False))

    def on_show(self, args):
        self.pages.jump("main")
        self.load()

    def on_hide(self):
        self.wanted = None
        self.thread.close()
        self.chats.clear()

    def back(self) -> None:
        self.thread.close()
        self.pages.go("main")
        self.load()

    def on_key(self, name, _state):
        if self.pages.current == "thread":
            if name == "Escape":
                self.thread.step_back() or self.back()
                return True
            return False
        if name in ("Return", "KP_Enter"):
            n = 0
        elif len(name) == 1 and name.isdigit() and name != "0":
            n = int(name) - 1
        else:
            return False
        rows = list(self.chats.rows.values())
        if n < len(rows):
            self.pick(rows[n].chat)
        return True

    def view(self, message: dict) -> None:
        """A photo or a video clicked: in the Inbox window's viewer (room to look at it)."""
        if self.thread.service is not None and self.thread.chat is not None:
            self.open_window(self.thread.service.name, self.thread.chat["id"], message["id"])

    def open_window(self, *args: str) -> None:
        self.hide()
        self.host.dispatch(["open", "messages", *args])

    # ── the chats ──

    def load(self) -> None:
        services = [s for s in self.services.list if s.state == CONNECTED]
        self.listed = {s.name for s in services}
        self.gathered = []
        self.pending = len(services)
        if not services:
            self.fill()
        self.asking += 1  # (answers to an earlier asking are dropped)
        for service in services:
            service.chats(lambda rows, service=service, asking=self.asking: self.on_chats(asking, service, rows),
                          limit=SHOWN)

    def on_chats(self, asking: int, service, rows: list[dict]) -> None:
        if asking != self.asking:
            return
        self.gathered += [dict(row, service=service.name) for row in rows]
        self.pending -= 1
        if self.pending <= 0 and self.shown:
            self.fill()

    def fill(self) -> None:
        chats = sorted(self.gathered, key=lambda c: c.get("ts", 0), reverse=True)
        self.chats.show(chats)
        self.chats.set_visible(bool(chats))
        self.vacant.set_visible(not chats)
        if not chats:
            self.vacant_text.set_label(self.why_empty())
        self.show_summary()

    def why_empty(self) -> str:
        services = self.services.list
        if not services:
            return "No account yet.\nOpen Inbox to add one."
        if any(s.state in WAITING for s in services):
            return "Waiting to be linked.\nOpen Inbox to finish."
        if all(s.state == LOGGED_OUT for s in services):
            return "Signed out.\nOpen Inbox to link again."
        if not any(s.state == CONNECTED for s in services):
            return "Connecting…"
        return "No messages yet"

    def show_summary(self) -> None:
        unread = self.services.unread
        names = " · ".join(s.name for s in self.services.list)
        said = f"{unread} unread" if unread else "Nothing unread"
        self.summary.set_label(f"{said} · {names}" if names else "No account")

    def pick(self, chat: dict, slide: bool = True) -> None:
        service = self.services.get(chat["service"])
        if service is None:
            return
        self.thread_page.title.set_label(chat["name"])
        self.thread.open(service, chat)
        attach(self.thread, service, chat)  # (a channel's footer, a forum's topics: after open)
        self.pages.go("thread") if slide else self.pages.jump("thread")
        self.thread.focus_field()

    # ── as things change ──

    def on_change(self, service, what, args) -> None:
        if not self.shown:
            return
        if what == "Message":
            self.thread.on_message(service, args[0], args[1])
        elif what == "Status":
            self.thread.on_status(service, *args)
        elif what == "ChatChanged":
            chat = dict(args[0], service=service.name)
            self.thread.on_chat_changed(service, chat)
            if self.pending > 0:  # (the list still being asked for takes it too: see InboxWindow.regather)
                self.gathered = [chat if key(c) == key(chat) else c for c in self.gathered]
            if self.pages.current == "main":
                if chat.get("archived"):
                    self.load()
                elif self.chats.update(chat):
                    self.chats.set_visible(True)
                    self.vacant.set_visible(False)
                else:
                    self.load()  # (pinned or unpinned: its place is the list's to say)
            self.show_summary()
        elif what == "History":
            self.thread.on_history(service, args[0])
            if not args[0] and self.pages.current == "main":
                self.load()
        elif what == "Deleted":
            self.thread.on_deleted(service, *args)
        elif what == "Progress":
            self.thread.on_progress(service, *args)
        elif what in ("Activity", "Presence"):
            self.thread.on_presence(service, what, args)
        elif what in ("added", "removed", "props"):
            self.go_wanted()
            connected = {s.name for s in self.services.list if s.state == CONNECTED}
            if what == "removed" and self.thread.service is service:
                self.back()
            elif self.pages.current == "main" and connected != self.listed:
                self.load()  # a service came, went, or finished connecting
            self.show_summary()
