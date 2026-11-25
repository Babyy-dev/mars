"""The Inbox window: the chats at the left (For you, All, or one account's: the title is the
switcher, switcher.py), the open conversation at the
right, in a normal window (shared.window.app_window) you move and close like an app's.
The launcher opens it ("Inbox"), so do the bar icon's right-click and
`mars-shell open messages [SERVICE CHAT]`.

With no account yet (or one waiting to be linked) the right side is where one is added:
the service's code to scan, drawn as it changes.

It lives in the host, so it opens at once, and holds its rows and pictures only while
open; a while after closing, the host unloads it whole (unload_after).
"""

from functools import partial

from gi.repository import Gdk, GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared import hypr
from mars_shell.shared.avatar import Avatar
from mars_shell.shared.elastic import elastic
from mars_shell.shared.motion import Presence
from mars_shell.shared.rows import box, label
from mars_shell.shared.tokens import CARD, CONTROL, DIVIDER, SLIDE_MS
from mars_shell.shared.window import app_window

from .accounts_page import CSS as ACCOUNTS_CSS, AccountsPage
from .chats import ChatList, choices, key
from .client import CONNECTED, WAITING, Services
from .chat.details import Details
from .chat.starred import StarredPage
from .apps import CSS as APPS_CSS, app_of, attach, for_you, list_bar
from .apps.whatsapp.status import StatusBook, StatusComposer, StatusStrip, StatusViewer
from .look import CSS as LOOK, GLYPH_INBOX, GLYPH_SEARCH, KIND_GLYPHS
from .chat.reactions import pick_emoji
from .chat.thread import Thread
from .chat.viewer import Viewer
from .switcher import ALL, YOU, Switcher, account_name

WIDTH, HEIGHT = 1100, 760
SIDE = 330            # px, the chat list
DETAILS = 340         # px, a chat's details card
PAGE = 80             # chats asked for at a time
SEARCH_MS = 160       # typing settles this long before the daemons are asked

CSS = LOOK + APPS_CSS + ACCOUNTS_CSS + f"""
.side {{ padding: 18px 10px 10px; border-right: 1px solid alpha(@fg, {DIVIDER}); }}
.side .switcher {{ margin: 0 4px 10px; padding: 2px 8px; border-radius: {CONTROL}px; }}
.side .switcher .chevron {{ font-size: 13px; min-width: 0; color: alpha(@fg, 0.45); }}
.side .section {{ margin: 12px 10px 4px; }}
.side .vacancy {{ padding: 28px 16px 8px; }}
.pane .thread-head .app-tag {{ margin-left: 8px; }}
.side entry.search-field {{ margin: 0 4px 10px; }}
.side .accounts {{ margin: 6px 4px 0; }}
.pane {{ padding: 14px 18px 16px; }}
.pane .thread-head {{ padding: 0 0 12px; border-bottom: 1px solid alpha(@fg, {DIVIDER}); }}
.pane .thread-head avatar {{ margin-left: 0; }}
.pane .thread-head button.call {{ min-width: 32px; min-height: 32px; }}
.pane .thread-head button.call label {{ font-size: 16px; }}
/* a chat's details (details.py): a card over the conversation's right side */
.details-holder {{ padding: 10px 10px 12px 0; }}
.details {{ background-color: @bg; border-radius: {CARD}px; border: 1px solid alpha(@fg, {DIVIDER});
  box-shadow: 0 8px 28px alpha(black, 0.35); }}
.details .top {{ padding: 10px 10px 4px 18px; }}
.details .top .title {{ font-weight: 600; }}
.details .body {{ padding: 0 14px 14px; }}
.details .hero {{ margin: 6px 0 10px; }}
.details .hero avatar {{ margin-bottom: 10px; }}
.details .hero .name {{ font-size: 18px; font-weight: 600; }}
.details .about {{ padding: 10px 12px; }}
.details .quiet {{ margin: 8px 10px 0; color: alpha(@fg, 0.45); }}
.details .group {{ margin-top: 10px; }}
.details .row avatar.lead {{ min-width: 0; margin-right: 10px; }}
.details .danger {{ color: @red; }}
.welcome {{ padding: 40px; }}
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
/* Status (status.py): the faces over the chats, and a post over the whole window */
.status-strip {{ margin: 0 0 8px; }}
.status-face {{ padding: 4px 3px; border-radius: {CONTROL}px; }}
.status-face .name {{ font-size: 11px; color: alpha(@fg, 0.75); }}
.status-face .ring {{ padding: 2px; border-radius: 999px; border: 2px solid transparent; }}
.status-face .ring.unseen {{ border-color: @accent; }}
.status-face .ring.seen {{ border-color: alpha(@fg, 0.25); }}
.status-face.muted {{ opacity: 0.45; }}  /* someone whose Status is muted: there, quiet */
.status-strip separator.muted-gap {{ margin: 10px 6px 22px; background-color: alpha(@fg, 0.15); min-width: 1px; }}
.status-face .badge {{ margin: 0 2px 2px 0; }}
.status-viewer {{ background-color: alpha(#0b0d10, 0.97); }}
.status-viewer label, .status-viewer button.icon > label {{ color: alpha(white, 0.92); }}
.status-viewer .sub {{ color: alpha(white, 0.6); }}
.status-top {{ padding: 12px 16px 8px; }}
.status-top .head {{ margin-top: 10px; }}
.status-top button.icon {{ min-width: 34px; min-height: 34px; }}
progressbar.status-bar trough {{ min-height: 3px; border-radius: 2px; background-color: alpha(white, 0.25); }}
progressbar.status-bar progress {{ min-height: 3px; border-radius: 2px; background-color: white; }}
.status-stage {{ margin: 6px 16px; border-radius: {CARD}px; }}
.status-text {{ border-radius: {CARD}px; padding: 40px; }}
.status-text .line {{ color: white; font-weight: 500; }}
.status-viewer .caption {{ padding: 4px 40px 2px; font-size: 15px; }}
.status-viewer .voice-glyph {{ font-size: 64px; }}
.status-foot {{ padding: 10px 16px 6px; }}
.status-foot entry.reply {{ background-color: alpha(white, 0.10); color: white; border-radius: {CONTROL}px;
  min-height: 38px; padding: 0 14px; }}
.status-foot button.pill {{ color: white; border-color: alpha(white, 0.3); }}
.status-viewer .said {{ padding-bottom: 12px; min-height: 18px; }}
textview.status-field, textview.status-field text {{ background: transparent; color: white; font-size: 34px;
  font-weight: 500; caret-color: white; }}
textview.status-field.small, textview.status-field.small text {{ font-size: 26px; }}
textview.status-field.smaller, textview.status-field.smaller text {{ font-size: 19px; }}
.status-composer .hint {{ color: alpha(white, 0.55); font-size: 34px; font-weight: 500; }}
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
        self.reload_timer = 0  # For you, asked for again after a change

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
        # Status: whoever posted, over the chats; their posts (and a post of yours) over everything
        self.book = StatusBook(self.status_changed)
        self.status_viewer = StatusViewer(on_post=self.post_status, on_closed=self.status_closed,
                                          on_mute=lambda person, muted: self.book.mute(
                                              person, muted, failed=self.status_viewer_said))
        layers.add_overlay(self.status_viewer)
        self.composer = StatusComposer(on_closed=self.status_closed)
        layers.add_overlay(self.composer)
        win.set_child(layers)

        side = box(True, "side", width_request=SIDE)
        self.switcher = Switcher(self.services, self.switched, self.unread_of)
        side.append(self.switcher)
        self.archived = False  # showing the archived chats instead
        self.search = Gtk.SearchEntry(css_classes=["search-field"], placeholder_text="Search")
        self.search.connect("search-changed", self.on_search)
        side.append(self.search)
        # what the account's app puts over its list, in its view (Telegram's folders)
        self.list_bar = None
        self.list_bar_slot = box(True)
        side.append(self.list_bar_slot)
        self.strip = StatusStrip(self.book, on_open=self.open_status, on_post=self.post_status)
        side.append(self.strip)
        self.chats = ChatList(self.pick, on_menu=self.chat_menu, badges=True)
        # nothing in this view: said under it (For you, when nothing waits)
        self.vacancy = label("", "sub", "vacancy", xalign=0.5, wrap=True, justify=Gtk.Justification.CENTER,
                             visible=False)
        listed = box(True)
        listed.append(self.chats)
        listed.append(self.vacancy)
        scroller = Gtk.ScrolledWindow(child=listed, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
        scroller.get_vadjustment().connect("value-changed", self.on_list_scrolled)
        wrap = elastic(scroller)
        wrap.set_vexpand(True)
        side.append(wrap)
        self.accounts_button = Gtk.Button(label="Accounts", css_classes=["plain", "accounts"], halign=Gtk.Align.START)
        self.accounts_button.connect("clicked", lambda _b: self.show_accounts())
        self.archived_button = Gtk.Button(label="Archived", css_classes=["plain", "accounts"], halign=Gtk.Align.END,
                                          hexpand=True)
        self.archived_button.connect("clicked", lambda _b: self.show_archived(not self.archived))
        self.starred_button = Gtk.Button(label="Starred", css_classes=["plain", "accounts"], halign=Gtk.Align.END)
        self.starred_button.connect("clicked", lambda _b: self.show_starred())
        foot = box(False, hexpand=False)  # (False said: the button's stretch stays in here)
        foot.append(self.accounts_button)
        foot.append(self.archived_button)
        foot.append(self.starred_button)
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
        # which app (and account) the chat is on: its tag beside the name
        named = box(False)
        named.append(self.head_name)
        self.head_tag = box(False, "app-tag", valign=Gtk.Align.CENTER)
        self.head_tag_glyph = label("", "app-glyph")
        self.head_tag_name = label("", "app-name")
        self.head_tag.append(self.head_tag_glyph)
        self.head_tag.append(self.head_tag_name)
        named.append(self.head_tag)
        words.append(named)
        words.append(self.head_sub)
        head.append(words)
        # the name (or the picture) opens the chat's details
        for part in (self.head_avatar, words):
            part.set_cursor(Gdk.Cursor.new_from_name("pointer"))
            click = Gtk.GestureClick()
            click.connect("released", lambda *_: self.toggle_details())
            part.add_controller(click)
        words.set_tooltip_text("Details")
        find = Gtk.Button(label=GLYPH_SEARCH, css_classes=["icon", "call"], valign=Gtk.Align.CENTER,
                          tooltip_text="Search this chat (Ctrl+F)")
        find.connect("clicked", lambda _b: self.thread.open_find())
        head.append(find)
        self.video_button = Gtk.Button(label=KIND_GLYPHS["video"], css_classes=["icon", "call"],
                                       valign=Gtk.Align.CENTER, tooltip_text="Video call")
        self.video_button.connect("clicked", lambda _b: self.start_call(video=True))
        head.append(self.video_button)
        self.call_button = Gtk.Button(label=KIND_GLYPHS["call"], css_classes=["icon", "call"],
                                      valign=Gtk.Align.CENTER, tooltip_text="Voice call")
        self.call_button.connect("clicked", lambda _b: self.start_call())
        head.append(self.call_button)
        pane.append(head)
        self.head_plain = ""  # what the line under the name says when nobody is typing or online
        self.thread = Thread(on_read=lambda service, chat: service.mark_read(chat["id"]),
                             pick_emoji=partial(pick_emoji, self.host), chars=56, vexpand=True,
                             on_open=lambda chat: self.pick(chat), on_view=self.view,
                             on_about=lambda text: self.head_sub.set_label(text or self.head_plain))
        pane.append(self.thread)
        self.chats.drafts = self.thread.drafts  # (a chat left with something written: "Draft:" in its row)
        self.thread.on_draft = self.chats.redraft
        # the details: a card grown out of the right edge, over the conversation
        over = Gtk.Overlay(child=pane)
        self.details = Details(on_close=self.close_details, on_say=self.thread.complain,
                               on_chat=lambda chat_id, name: self.thread.open_mentioned(chat_id, name))
        self.details_presence = Presence(self.details, origin=(1.0, 0.3), shrink=0.94)
        holder = box(True, "details-holder", halign=Gtk.Align.END, valign=Gtk.Align.FILL, visible=False,
                     width_request=DETAILS)
        holder.append(self.details_presence)
        self.details_presence.set_vexpand(True)
        over.add_overlay(holder)
        self.details_holder = holder
        self.stack.add_named(over, "thread")

        # nothing open
        nothing = box(True, "welcome", valign=Gtk.Align.CENTER, spacing=10)
        nothing.append(label(GLYPH_INBOX, "glyph", "vacant", xalign=0.5))
        nothing.append(label("Pick a chat", "sub", xalign=0.5))
        self.stack.add_named(nothing, "nothing")

        # your starred messages, from every chat
        self.starred_page = StarredPage(on_go=self.go_starred)
        self.stack.add_named(self.starred_page, "starred")

        # accounts: add one, link it, remove it (accounts_page.py); one just linked: on to its chats
        self.accounts_page = AccountsPage(self.services,
                                          on_linked=lambda _s: self.stack.set_visible_child_name("nothing"))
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

    # ── Status ──

    def status_services(self) -> list:
        return [s for s in self.services.list if s.state == CONNECTED and app_of(s.name).status]

    def status_changed(self) -> None:
        searching = bool(self.search.get_text().strip()) or self.archived
        # Status shows in All and in its own app's view; For you is about who waits for you
        shown = [s for s in self.status_services() if self.switcher.view in (ALL, s.name)]
        self.strip.show([] if searching else shown)
        self.status_viewer.refresh(self.book.people())

    def open_status(self, person) -> None:
        self.solid()
        self.status_viewer.open(self.book.people(), person)

    def post_status(self, service=None) -> None:
        service = service or next(iter(self.status_services()), None)
        if service is not None:
            self.solid()
            self.composer.open(service)

    def status_viewer_said(self, why: str) -> None:
        """Something the Status viewer was asked to do couldn't be done: said under the post."""
        self.status_viewer.said.set_label(why[:1].upper() + why[1:])

    def status_closed(self) -> None:
        if not self.status_viewer.get_visible() and not self.composer.get_visible():
            self.unsolidify()

    def solid(self) -> None:
        """The window at full strength (not see-through) while a picture fills it."""
        if self.unsolid is None:
            address = hypr.window_of(self.win.get_title())
            self.unsolid = hypr.solid(address) if address else None

    def unsolidify(self) -> None:
        if self.unsolid is not None:
            self.unsolid()
            self.unsolid = None

    # ── the viewer ──

    def view(self, message: dict) -> None:
        self.thread.covered = True
        self.thread.want_motion()
        self.solid()  # (a photo or a video is shown at full strength)
        self.viewer.open(self.thread.items, self.thread.fetch_for, self.thread.small, message["id"],
                         stream=self.thread.stream_for)

    def viewer_closed(self) -> None:
        self.thread.covered = False
        self.thread.want_motion()
        self.unsolidify()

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
        if any(s.state == CONNECTED for s in services) and not any(s.state in WAITING for s in services):
            self.stack.set_visible_child_name("nothing")
        else:
            self.show_accounts()  # none yet, or one waiting to be linked: that comes first
        self.load()
        self.book.load(self.status_services())

    def on_hide(self):
        self.wanted = None
        self.status_viewer.close()
        self.composer.close()
        self.viewer.close(now=True)
        self.thread.close()
        self.chats.clear()
        self.chats.choose(None)
        if self.search_timer:
            GLib.source_remove(self.search_timer)
            self.search_timer = 0
        if self.reload_timer:
            GLib.source_remove(self.reload_timer)
            self.reload_timer = 0

    def on_key(self, name, _state):
        if self.composer.get_visible():
            return self.composer.on_key(name)  # (the rest is typing)
        if self.status_viewer.get_visible():
            return self.status_viewer.on_key(name)
        if self.viewer.get_visible():
            self.viewer.on_key(name, _state)
            return True  # (nothing reaches the field under it)
        if name in ("f", "F") and _state & Gdk.ModifierType.CONTROL_MASK and self.thread.chat is not None:
            self.thread.open_find()
            return True
        if name == "Escape":
            if self.details_holder.get_visible():
                self.close_details()
            elif self.search.get_text():
                self.search.set_text("")
            elif self.thread.chat is not None and self.thread.step_back():
                pass
            elif self.thread.chat is not None:
                self.thread.close()
                self.chats.choose(None)
                self.close_details()
                self.stack.set_visible_child_name("nothing")
            elif self.archived:  # (back to the chats before the window goes)
                self.show_archived(False)
            elif self.stack.get_visible_child_name() in ("starred", "accounts") and \
                    any(s.state == CONNECTED for s in self.services.list):
                self.stack.set_visible_child_name("nothing")
            else:
                self.hide()
            return True
        return False

    # ── the chats ──

    # ── the switcher ──

    def switched(self, _view: str) -> None:
        if self.list_bar is not None:
            self.list_bar_slot.remove(self.list_bar)
        service = self.services.get(self.switcher.view) if self.switcher.view not in (YOU, ALL) else None
        self.list_bar = list_bar(service, lambda _key: self.load()) if service else None
        if self.list_bar is not None:
            self.list_bar_slot.append(self.list_bar)
        self.show_archived(False) if self.archived else self.load()
        self.status_changed()
        self.search.set_placeholder_text("Search" if self.switcher.view in (YOU, ALL)
                                         else f"Search {self.switcher.name()}")

    def unread_of(self, view: str) -> int:
        """What the switcher's menu says beside a view: the daemons' own unread counts."""
        return sum(s.unread for s in self.switcher.services_for(view)) if view != ALL else 0

    def in_view(self, chat: dict) -> bool:
        view = self.switcher.view
        return view in (YOU, ALL) or chat.get("service") == view

    def reload_soon(self) -> None:
        """For you again, a moment after a change (a busy group changes every second)."""
        if not self.reload_timer:
            def again() -> bool:
                self.reload_timer = 0
                if self.shown:
                    self.load(self.limit)
                return GLib.SOURCE_REMOVE
            self.reload_timer = GLib.timeout_add(400, again)

    def load(self, limit: int = PAGE) -> None:
        services = self.switcher.services_for()
        self.gathered = []
        self.full = False
        self.pending = len(services)
        self.limit = limit
        query = self.search.get_text().strip()
        if not services:
            self.chats.clear()
        self.asking += 1  # (answers to an earlier asking are dropped: a search typed on)
        bar = self.list_bar if not self.archived and not query else None
        if bar is not None:
            bar.refresh()  # (its counts)
        for service in services:
            got = lambda rows, service=service, asking=self.asking: self.on_chats(asking, service, rows)  # noqa: E731
            if bar is not None and bar.chats(got, limit):
                continue  # (a folder of it: what its rules hold)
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
            chats = sorted(self.gathered, key=lambda c: (not c.get("pinned"), 0 if c.get("pinned")
                                                         else -c.get("ts", 0)))
            view, searching = self.switcher.view, bool(self.search.get_text().strip()) or self.archived
            self.chats.badges = view in (YOU, ALL)
            if view == YOU and not searching:
                waiting = [c for c in chats if for_you(c)]
                people = sorted((c for c in waiting if not c.get("mentioned") or not c.get("group")),
                                key=lambda c: -c.get("ts", 0))
                named = sorted((c for c in waiting if c.get("mentioned") and c.get("group")),
                               key=lambda c: -c.get("ts", 0))
                self.chats.show([("Waiting for you", people), ("Mentions", named)])
                quiet = sum(1 for c in chats if (c.get("unread") or c.get("marked")) and not for_you(c))
                self.vacancy.set_label(("Nothing waits for you." if not waiting else "") +
                                       (f"\n{quiet} other chats have something unread, in All." if quiet else ""))
                self.vacancy.set_visible(not waiting or quiet > 0)
            else:
                self.chats.show(chats)
                self.vacancy.set_visible(not chats)
                self.vacancy.set_label("No chats here." if not searching else "Nothing found.")

    def regather(self, chat: dict) -> None:
        """A chat changed while the list is still being asked for: the rows the services
        have already given take the change too (else the slowest service's answer would
        put back what the others' older ones said)."""
        if self.pending > 0:
            self.gathered = [chat if key(c) == key(chat) else c for c in self.gathered]

    def on_list_scrolled(self, adj) -> None:
        if self.more and self.pending <= 0 and adj.get_value() > adj.get_upper() - adj.get_page_size() - 200:
            self.more = False
            self.load(self.limit + PAGE)

    def on_search(self, _entry) -> None:
        if self.search_timer:
            GLib.source_remove(self.search_timer)
        self.status_changed()  # (not over what was searched for)

        def ask():
            self.search_timer = 0
            self.load()
            return GLib.SOURCE_REMOVE
        self.search_timer = GLib.timeout_add(SEARCH_MS, ask)

    def show_archived(self, archived: bool) -> None:
        """The archived chats in the list, or the others again."""
        self.archived = archived
        self.switcher.say("Archived" if archived else None)
        self.archived_button.set_label("Back to chats" if archived else "Archived")
        self.search.set_visible(not archived)
        self.list_bar_slot.set_visible(not archived)  # (its folders aren't of the archive)
        self.status_changed()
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
        # (what kind of chat, where the app tells: "channel", "forum", "bot"; else group or not)
        kind = chat.get("kind") or ("group" if chat.get("group") else "")
        self.head_plain = " · ".join(part for part in (chat.get("about", ""), kind) if part)
        app = app_of(service.name)
        self.head_tag.set_css_classes(["app-tag", app.css])
        self.head_tag_glyph.set_label(app.glyph)
        self.head_tag_name.set_label(account_name(service, self.switcher.accounts()))
        self.head_sub.set_label(self.head_plain)
        if chat.get("group") and chat.get("kind", "") in ("", "group"):  # (not a channel's thousands)
            # who's in it, as the phone says it: "Alice, Frank, Olivia and 5 others"
            def got(rows, chat_id=chat["id"]) -> None:
                if self.thread.chat is None or self.thread.chat["id"] != chat_id or not rows:
                    return
                names = [name for _id, name in rows]
                shown = ", ".join(names[:3]) + (f" and {len(names) - 3} others" if len(names) > 3 else "")
                said = self.head_sub.get_label() == self.head_plain
                self.head_plain = f"{shown}, You" if len(names) <= 3 else shown
                if said:
                    self.head_sub.set_label(self.head_plain)
            service.members(chat["id"], got, failed=lambda _why: None)
        # (a group's call is left to the phone; an app without calls here has none)
        self.call_button.set_visible(app.calls and not chat.get("group"))
        self.video_button.set_visible(app.calls and not chat.get("group"))
        self.thread.open(service, chat)
        attach(self.thread, service, chat)  # (a channel's footer, a forum's topics: after open)
        if self.details_holder.get_visible():
            self.details.show_chat(service, chat)
        self.chats.choose((chat["service"], chat["id"]))
        self.stack.set_visible_child_name("thread")
        self.thread.focus_field()

    # ── starred messages ──

    def show_starred(self) -> None:
        names = {chat_id: row.chat.get("name", "") for (_service, chat_id), row in self.chats.rows.items()} \
            if isinstance(self.chats.rows, dict) else {}
        self.thread.close()
        self.chats.choose(None)
        self.starred_page.show_starred(self.services.list, names)
        self.close_details()
        self.stack.set_visible_child_name("starred")

    def go_starred(self, service, chat_id: str, message: dict) -> None:
        def got(chat) -> None:
            if chat:
                self.pick(dict(chat, service=service.name))
                self.thread.seek(message["id"], message.get("ts", 0))
        service.chat(chat_id, got)

    # ── a chat's details ──

    def toggle_details(self) -> None:
        if self.details_holder.get_visible():
            self.close_details()
        elif self.thread.chat is not None and self.thread.service is not None:
            self.details.show_chat(self.thread.service, self.thread.chat)
            self.details_holder.set_visible(True)
            self.details_presence.enter()

    def close_details(self) -> None:
        if self.details_holder.get_visible():
            self.details_presence.leave(then=lambda: self.details_holder.set_visible(False))

    def start_call(self, video: bool = False) -> None:
        service, chat = self.thread.service, self.thread.chat
        if service is None or chat is None:
            return
        said = self.head_plain

        def failed(why: str) -> None:
            self.head_sub.set_label(f"Couldn't call: {why}")
            self.once(4000, lambda: self.head_sub.set_label(said))
        service.start_call(chat["id"], failed=failed, video=video)

    # ── accounts ──

    def show_accounts(self) -> None:
        self.thread.close()
        self.chats.choose(None)
        self.accounts_page.open()
        self.stack.set_visible_child_name("accounts")

    # ── as things change ──

    def on_change(self, service, what, args) -> None:
        if not self.shown:
            return
        if what == "Message":
            if self.book.on_message(service, args[0], args[1]):
                return
            self.thread.on_message(service, args[0], args[1])
            self.viewer.landed(args[1])
        elif what == "Status":
            self.thread.on_status(service, *args)
        elif what == "ChatChanged":
            chat = dict(args[0], service=service.name)
            self.thread.on_chat_changed(service, chat)
            self.regather(chat)
            if bool(chat.get("archived")) != self.archived:
                if key(chat) in self.chats.rows:  # (archived, or back from it: it leaves this list)
                    self.load(self.limit)
            elif not self.in_view(chat):
                pass  # (another account's chat: not in this list)
            elif self.switcher.view == YOU and not self.search.get_text().strip():
                if key(chat) in self.chats.rows or for_you(chat):
                    self.chats.update(chat)  # (its row now, its place in a moment)
                    self.reload_soon()
            elif not self.search.get_text().strip() and not self.chats.update(chat):
                self.load(self.limit)
            elif self.list_bar is not None and self.list_bar.chosen:
                self.reload_soon()  # (a folder's rules may take it in or out now)
        elif what == "History":
            self.thread.on_history(service, args[0])
            if not args[0]:
                self.load(self.limit)
        elif what == "Deleted":
            if self.book.on_deleted(service, *args):
                return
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
            if self.stack.get_visible_child_name() == "accounts":
                self.accounts_page.refresh()  # (not under its Remove menu: it waits for that)
            if what == "removed":
                if self.switcher.view == service.name:
                    self.switcher.set_view(YOU)
                    self.switched(YOU)
                self.book.drop(service.name)
                self.chats.drop(service.name)
                if self.thread.service is service:
                    self.show_accounts()
            elif service.state == CONNECTED and not any(k[0] == service.name for k in self.chats.rows):
                self.load()
                if app_of(service.name).status:
                    self.book.load([service])
