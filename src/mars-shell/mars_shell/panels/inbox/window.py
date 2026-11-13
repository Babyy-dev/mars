"""The Inbox window: every chat of every service at the left, the open conversation at the
right, in a normal window (shared.window.app_window) you move and close like an app's.
The launcher opens it ("Inbox"), so do the bar icon's right-click and
`mars-shell open messages [SERVICE CHAT]`.

With no account yet (or one waiting to be linked) the right side is where one is added:
the service's code to scan, drawn as it changes.

It lives in the host, so it opens at once, and holds its rows and pictures only while
open; a while after closing, the host unloads it whole (unload_after).
"""

from gi.repository import GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.panels.wifi.qr import QrCode
from mars_shell.shared import hypr
from mars_shell.shared.avatar import Avatar
from mars_shell.shared.elastic import elastic
from mars_shell.shared.rows import box, label
from mars_shell.shared.spinner import Spinner
from mars_shell.shared.tokens import CONTROL, DIVIDER, SLIDE_MS
from mars_shell.shared.window import app_window

from . import accounts
from .chats import ChatList, choices, key
from .client import CONNECTED, LOGGED_OUT, PAIRING, Services
from .look import CSS as LOOK, GLYPH_INBOX, KIND_GLYPHS
from .thread import Thread
from .viewer import Viewer

WIDTH, HEIGHT = 1100, 760
SIDE = 330            # px, the chat list
PAGE = 80             # chats asked for at a time
SEARCH_MS = 160       # typing settles this long before the daemons are asked
CONFIRM_MS = 3000     # Remove asks again for this long

CSS = LOOK + f"""
.side {{ padding: 18px 10px 10px; border-right: 1px solid alpha(@fg, {DIVIDER}); }}
.side .headline {{ margin: 0 8px 12px; }}
.side entry.search-field {{ margin: 0 4px 10px; }}
.side .accounts {{ margin: 6px 4px 0; }}
.pane {{ padding: 14px 18px 16px; }}
.pane .thread-head {{ padding: 0 0 12px; border-bottom: 1px solid alpha(@fg, {DIVIDER}); }}
.pane .thread-head avatar {{ margin-left: 0; }}
.pane .thread-head button.call {{ min-width: 32px; min-height: 32px; }}
.pane .thread-head button.call label {{ font-size: 16px; }}
.welcome {{ padding: 40px; }}
.qrtile {{ background-color: white; border-radius: {CONTROL + 4}px; padding: 16px; }}
.qrtile .qr {{ color: black; }}  /* (on the code itself: a camera wants black on white) */
.steps {{ margin-top: 4px; }}
/* the viewer, over the whole window */
/* dark in either theme: the picture is what's lit (its ground: viewer.Backdrop, the
   conversation dimmed and blurred) */
.viewer label, .viewer button.icon label {{ color: alpha(white, 0.92); }}
.viewer .sub {{ color: alpha(white, 0.6); }}
.viewer-top {{ padding: 12px 14px 8px 20px; }}
.viewer-top button.icon {{ margin-left: 6px; min-width: 34px; min-height: 34px; }}
.viewer button.step {{ margin: 0 12px; min-width: 40px; min-height: 40px; border-radius: 20px;
  background-color: alpha(@fg, 0.10); }}
.viewer button.step label {{ font-size: 20px; }}
.viewer-progress {{ font-size: 15px; padding: 10px 16px; border-radius: 22px; background-color: alpha(black, 0.5); color: white; }}
.viewer-caption {{ padding: 8px 40px 16px; }}
.viewer-controls {{ padding: 28px 16px 10px; background-image: linear-gradient(to top, alpha(black, 0.55), alpha(black, 0)); }}
.viewer-strip {{ margin: 0 0 6px; }}
"""


class InboxWindow(Panel):
    name = "messages"
    css = CSS
    unload_after = 300

    def __init__(self, host):
        super().__init__(host)
        self.services = Services.shared()
        self.services.watch(self.on_change)
        self.wanted = None  # (service, chat) to open once its service is connected
        self.search_timer = 0
        self.pending = 0
        self.gathered: list[dict] = []
        self.asking = 0
        self.more = self.full = False
        self.limit = PAGE
        self.confirming = None

    # ── building ──

    def build(self):
        win = self.win = app_window(self.host, "messages", "Inbox", WIDTH, HEIGHT)
        win.connect("close-request", lambda _w: self.hide() or True)
        # on another workspace, or behind what you're working in, it isn't being read
        win.connect("notify::is-active", lambda w, _p: self.thread.attend(w.is_active()))
        outer = box(False)
        layers = Gtk.Overlay(child=outer)
        self.unsolid = None  # puts back the window's own see-through (hypr.solid)
        self.viewer = Viewer(outer, on_closed=self.viewer_closed, hero_of=lambda key: self.thread.in_sight(key),
                             on_show=lambda key: self.thread.reveal(key))
        layers.add_overlay(self.viewer)
        win.set_child(layers)

        side = box(True, "side", width_request=SIDE)
        self.headline = label("Inbox", "headline")
        side.append(self.headline)
        self.archived = False  # showing the archived chats instead
        self.search = Gtk.SearchEntry(css_classes=["search-field"], placeholder_text="Search")
        self.search.connect("search-changed", self.on_search)
        side.append(self.search)
        self.chats = ChatList(self.pick, on_menu=self.chat_menu)
        scroller = Gtk.ScrolledWindow(child=self.chats, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
        scroller.get_vadjustment().connect("value-changed", self.on_list_scrolled)
        wrap = elastic(scroller)
        wrap.set_vexpand(True)
        side.append(wrap)
        self.accounts_button = Gtk.Button(label="Accounts", css_classes=["plain", "accounts"], halign=Gtk.Align.START)
        self.accounts_button.connect("clicked", lambda _b: self.show_accounts())
        self.archived_button = Gtk.Button(label="Archived", css_classes=["plain", "accounts"], halign=Gtk.Align.END,
                                          hexpand=True)
        self.archived_button.connect("clicked", lambda _b: self.show_archived(not self.archived))
        foot = box(False, hexpand=False)  # (False said: the button's stretch stays in here)
        foot.append(self.accounts_button)
        foot.append(self.archived_button)
        side.append(foot)
        outer.append(side)

        self.stack = Gtk.Stack(transition_type=Gtk.StackTransitionType.CROSSFADE, transition_duration=SLIDE_MS,
                               hexpand=True)
        outer.append(self.stack)

        # a conversation
        pane = box(True, "pane")
        head = box(False, "thread-head")
        self.head_avatar = Avatar(40)
        head.append(self.head_avatar)
        words = box(True, valign=Gtk.Align.CENTER, hexpand=True)
        self.head_name = label("", "title")
        self.head_sub = label("", "sub")
        words.append(self.head_name)
        words.append(self.head_sub)
        head.append(words)
        self.call_button = Gtk.Button(label=KIND_GLYPHS["call"], css_classes=["icon", "call"],
                                      valign=Gtk.Align.CENTER, tooltip_text="Voice call")
        self.call_button.connect("clicked", lambda _b: self.start_call())
        head.append(self.call_button)
        pane.append(head)
        self.head_plain = ""  # what the line under the name says when nobody is typing or online
        self.thread = Thread(on_read=lambda service, chat: service.mark_read(chat["id"]), chars=56, vexpand=True,
                             on_open=lambda chat: self.pick(chat), on_view=self.view,
                             on_about=lambda text: self.head_sub.set_label(text or self.head_plain))
        pane.append(self.thread)
        self.stack.add_named(pane, "thread")

        # nothing open
        nothing = box(True, "welcome", valign=Gtk.Align.CENTER, spacing=10)
        nothing.append(label(GLYPH_INBOX, "glyph", "vacant", xalign=0.5))
        nothing.append(label("Pick a chat", "sub", xalign=0.5))
        self.stack.add_named(nothing, "nothing")

        # accounts: add one, link it, remove it
        self.accounts_page = box(True, "welcome", valign=Gtk.Align.CENTER, halign=Gtk.Align.CENTER, spacing=14)
        self.stack.add_named(self.accounts_page, "accounts")

    def unload(self) -> None:
        """The host lets it go a while after closing: stop hearing the daemons first, or
        they'd keep the old window alive behind the next one."""
        self.services.unwatch(self.on_change)
        super().unload()

    # ── open and closed ──

    def show(self, args=()) -> None:
        """`open messages SERVICE CHAT`: that chat, open already or not."""
        super().show(args)
        args = list(args)
        if len(args) >= 2:
            self.wanted = (args[0], args[1], args[2] if len(args) >= 3 else "")
            self.go_wanted()

    def go_wanted(self) -> None:
        """Open the chat that was asked for, once its service is there to ask (and in the
        viewer, a photo or a video of it: the peek's click on one)."""
        if self.wanted is None:
            return
        service = self.services.get(self.wanted[0])
        if service is None or service.state != CONNECTED:
            return
        (_name, chat_id, message_id), self.wanted = self.wanted, None

        def got(chat) -> None:
            if not chat or not self.shown:
                return
            self.pick(dict(chat, service=service.name))
            if message_id:
                self.view_when_here(message_id)
        service.chat(chat_id, got)

    # ── the viewer ──

    def view(self, message: dict) -> None:
        self.thread.covered = True
        self.thread.want_motion()
        if self.unsolid is None:  # (a photo or a video is shown at full strength)
            address = hypr.window_of(self.win.get_title())
            self.unsolid = hypr.solid(address) if address else None
        self.viewer.open(self.thread.items, self.thread.fetch_for, self.thread.small, message["id"],
                         stream=self.thread.stream_for)

    def viewer_closed(self) -> None:
        self.thread.covered = False
        self.thread.want_motion()
        if self.unsolid is not None:
            self.unsolid()
            self.unsolid = None

    def view_when_here(self, message_id: str, tries: int = 30) -> None:
        """In the viewer once the conversation has it (its first page is on its way)."""
        bubble = self.thread.bubbles.get(message_id)
        if bubble is not None:
            self.view(bubble.message)
        elif tries > 0:
            GLib.timeout_add(100, lambda: self.view_when_here(message_id, tries - 1) and False)

    def on_show(self, args):
        self.search.set_text("")
        services = self.services.list
        if any(s.state == CONNECTED for s in services) and not any(s.state == PAIRING for s in services):
            self.stack.set_visible_child_name("nothing")
        else:
            self.show_accounts()  # none yet, or one waiting to be linked: that comes first
        self.load()

    def on_hide(self):
        self.wanted = None
        self.viewer.close(now=True)
        self.thread.close()
        self.chats.clear()
        self.chats.choose(None)
        if self.search_timer:
            GLib.source_remove(self.search_timer)
            self.search_timer = 0

    def on_key(self, name, _state):
        if self.viewer.get_visible():
            self.viewer.on_key(name, _state)
            return True  # (nothing reaches the field under it)
        if name == "Escape":
            if self.search.get_text():
                self.search.set_text("")
            elif self.thread.chat is not None and self.thread.step_back():
                pass
            elif self.thread.chat is not None:
                self.thread.close()
                self.chats.choose(None)
                self.stack.set_visible_child_name("nothing")
            else:
                self.hide()
            return True
        return False

    # ── the chats ──

    def load(self, limit: int = PAGE) -> None:
        services = [s for s in self.services.list if s.state == CONNECTED]
        self.gathered = []
        self.full = False
        self.pending = len(services)
        self.limit = limit
        query = self.search.get_text().strip()
        if not services:
            self.chats.clear()
        self.asking += 1  # (answers to an earlier asking are dropped: a search typed on)
        for service in services:
            got = lambda rows, service=service, asking=self.asking: self.on_chats(asking, service, rows)  # noqa: E731
            if self.archived:
                service.archived(got, limit=limit)
            else:
                service.chats(got, limit=limit, search=query)

    def on_chats(self, asking: int, service, rows: list[dict]) -> None:
        if asking != self.asking:
            return
        self.gathered += [dict(row, service=service.name) for row in rows]
        self.full = self.full or len(rows) >= self.limit  # a service that gave all we asked may have more
        self.pending -= 1
        if self.pending <= 0 and self.shown:
            self.more = self.full
            # pinned first (in the order each service gave), then the newest
            self.chats.show(sorted(self.gathered, key=lambda c: (not c.get("pinned"), 0 if c.get("pinned")
                                                                 else -c.get("ts", 0))))

    def on_list_scrolled(self, adj) -> None:
        if self.more and self.pending <= 0 and adj.get_value() > adj.get_upper() - adj.get_page_size() - 200:
            self.more = False
            self.load(self.limit + PAGE)

    def on_search(self, _entry) -> None:
        if self.search_timer:
            GLib.source_remove(self.search_timer)

        def ask():
            self.search_timer = 0
            self.load()
            return GLib.SOURCE_REMOVE
        self.search_timer = GLib.timeout_add(SEARCH_MS, ask)

    def show_archived(self, archived: bool) -> None:
        """The archived chats in the list, or the others again."""
        self.archived = archived
        self.headline.set_label("Archived" if archived else "Inbox")
        self.archived_button.set_label("Back to chats" if archived else "Archived")
        self.search.set_visible(not archived)
        self.load()

    def chat_menu(self, chat: dict) -> list:
        service = self.services.get(chat["service"])

        def failed(why: str) -> None:
            if self.thread.chat is not None and self.thread.chat["id"] == chat["id"]:
                self.thread.complain(f"Couldn't: {why}")
        return choices(service, chat, failed)

    def pick(self, chat: dict) -> None:
        service = self.services.get(chat["service"])
        if service is None:
            return
        self.head_avatar.set(chat["name"], chat.get("picture", ""))
        self.head_name.set_label(chat["name"])
        # under the title: what kind of chat it is, and under a number, the name they gave themselves
        self.head_plain = " · ".join(part for part in (
            chat.get("about", ""), service.name, "group" if chat.get("group") else "") if part)
        self.head_sub.set_label(self.head_plain)
        self.call_button.set_visible(not chat.get("group"))  # (a group's call is left to the phone)
        self.thread.open(service, chat)
        self.chats.choose((chat["service"], chat["id"]))
        self.stack.set_visible_child_name("thread")
        self.thread.focus_field()

    def start_call(self) -> None:
        service, chat = self.thread.service, self.thread.chat
        if service is None or chat is None:
            return
        said = self.head_plain

        def failed(why: str) -> None:
            self.head_sub.set_label(f"Couldn't call: {why}")
            self.once(4000, lambda: self.head_sub.set_label(said))
        service.start_call(chat["id"], failed=failed)

    # ── accounts ──

    def show_accounts(self) -> None:
        self.thread.close()
        self.chats.choose(None)
        self.fill_accounts()
        self.stack.set_visible_child_name("accounts")

    def fill_accounts(self) -> None:
        page = self.accounts_page
        while child := page.get_first_child():
            page.remove(child)
        if not accounts.installed():
            page.append(label(GLYPH_INBOX, "glyph", "vacant", xalign=0.5))
            page.append(label("The inbox is still being built", "title", xalign=0.5))
            page.append(label("Its first build takes a few minutes after setup. Open this again then.",
                              "sub", xalign=0.5))
            return
        for service_id, name, how in accounts.KNOWN:
            service = self.services.get(name)
            card = box(True, spacing=10, halign=Gtk.Align.CENTER)
            card.append(label(name, "headline", xalign=0.5))
            if service is None:
                card.append(label("Not set up on this computer.", "sub", xalign=0.5))
                add = Gtk.Button(label=f"Add {name}", css_classes=["primary"], halign=Gtk.Align.CENTER)
                add.connect("clicked", lambda b, i=service_id: (b.set_sensitive(False), accounts.add(i)))
                card.append(add)
            elif service.state == PAIRING and service.pairing_code:
                tile = box(False, "qrtile", halign=Gtk.Align.CENTER)
                code = QrCode(scale=2)
                code.set_text(service.pairing_code)
                tile.append(code)
                card.append(tile)
                card.append(Gtk.Label(label=how, css_classes=["sub", "steps"], xalign=0.5, wrap=True,
                                      max_width_chars=44, justify=Gtk.Justification.CENTER))
                card.append(self.remove_button(service_id, service, "Cancel"))
            elif service.state == CONNECTED:
                card.append(label(f"Linked{' as ' + service.account if service.account else ''}.", "sub", xalign=0.5))
                card.append(self.remove_button(service_id, service, f"Remove {name}"))
            elif service.state == LOGGED_OUT:
                card.append(label("Signed out: the phone no longer lists this computer.", "sub", xalign=0.5))
                again = Gtk.Button(label="Link Again", css_classes=["primary"], halign=Gtk.Align.CENTER)
                again.connect("clicked", lambda b, i=service_id: (b.set_sensitive(False), accounts.add(i)))
                card.append(again)
            else:
                waiting = box(False, spacing=8, halign=Gtk.Align.CENTER)
                waiting.append(Spinner(True))
                waiting.append(label("Connecting…", "sub"))
                card.append(waiting)
                card.append(self.remove_button(service_id, service, "Cancel"))
            page.append(card)

    def remove_button(self, service_id: str, service, text: str) -> Gtk.Button:
        """Removing asks once more (the same button, for a moment), then signs out."""
        button = Gtk.Button(label=text, css_classes=["plain", "filled"], halign=Gtk.Align.CENTER)

        def clicked(_b):
            if text != "Cancel" and self.confirming != service_id:
                self.confirming = service_id
                button.set_label("Really remove? The phone unlinks this computer")

                def lapse():
                    if self.confirming == service_id:
                        self.confirming = None
                        if self.shown and self.stack.get_visible_child_name() == "accounts":
                            self.fill_accounts()
                self.once(CONFIRM_MS, lapse)
                return
            self.confirming = None
            button.set_sensitive(False)
            # signed out by the daemon itself where it can; either way the unit goes
            if service.state == CONNECTED:
                # once: when the daemon has answered, or after a while if it never does (a
                # second, late removal would take away an account added again meanwhile)
                removed = []

                def remove(*_a) -> bool:
                    if not removed:
                        removed.append(True)
                        accounts.remove(service_id)
                    return GLib.SOURCE_REMOVE
                service.logout(remove, failed=remove)
                GLib.timeout_add_seconds(8, remove)
            else:
                accounts.remove(service_id)
        button.connect("clicked", clicked)
        return button

    # ── as things change ──

    def on_change(self, service, what, args) -> None:
        if not self.shown:
            return
        if what == "Message":
            self.thread.on_message(service, args[0], args[1])
            self.viewer.landed(args[1])
        elif what == "Status":
            self.thread.on_status(service, *args)
        elif what == "ChatChanged":
            chat = dict(args[0], service=service.name)
            if bool(chat.get("archived")) != self.archived:
                if key(chat) in self.chats.rows:  # (archived, or back from it: it leaves this list)
                    self.load(self.limit)
            elif not self.search.get_text().strip() and not self.chats.update(chat):
                self.load(self.limit)
        elif what == "History":
            self.thread.on_history(service, args[0])
            if not args[0]:
                self.load(self.limit)
        elif what == "Deleted":
            self.thread.on_deleted(service, *args)
        elif what == "Progress":
            self.thread.on_progress(service, *args)
            if args[3] > 0:
                self.viewer.show_progress(args[1], min(1.0, args[2] / args[3]))
            else:  # (nothing of nothing: the fetch stopped)
                self.viewer.on_failed(args[1])
        elif what == "Checked":
            self.viewer.on_checked(args[1], args[2])
        elif what in ("Activity", "Presence"):
            self.thread.on_presence(service, what, args)
        elif what in ("added", "removed", "props"):
            self.go_wanted()
            on_accounts = self.stack.get_visible_child_name() == "accounts"
            if on_accounts:
                self.fill_accounts()
            if what == "removed":
                self.chats.drop(service.name)
                if self.thread.service is service:
                    self.show_accounts()
            elif service.state == CONNECTED and not any(k[0] == service.name for k in self.chats.rows):
                self.load()
                if on_accounts and what == "props":
                    self.stack.set_visible_child_name("nothing")
