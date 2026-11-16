"""The bar's inbox icon: there while any inbox daemon runs (an account is set up), with how
many messages wait unread, muted and archived chats aside. Dim with nothing unread.

Click: the peek panel (the latest chats, answer from there). Right-click: the Inbox window.
The tooltip says how many per service.

The feed also owns the call card (call.py): a call that rings or is on shows under the
icon, whatever else is open. And it keeps the names of the latest chats (`recent`), for
the launcher's "Message Judy" rows: asked of a daemon again a moment after its chats change,
never as the launcher opens.
"""

from gi.repository import GLib, Gtk

from mars_shell.shared.tokens import SLIDE_MS

from .call import CallCard
from .client import CONNECTED, LOGGED_OUT, WAITING, Services
from .look import GLYPH_INBOX

RECENT = 40              # chats per service the launcher can name
RECENT_SETTLE_MS = 3000  # after a chat changes, before the list is asked for again

CSS = """
.inbox { padding: 0 2px; }
.inbox .num { margin-left: 3px; }
.inbox.quiet .glyph { opacity: 0.6; }
.inbox.away .glyph { opacity: 0.35; }
"""


class Indicator:
    """The icon on one bar: a Module in a Revealer that slides it in."""

    def __init__(self, host, feed: "Feed"):
        from mars_shell.panels.bar.panel import Module  # (bar/panel.py imports this file)
        self.module = Module("inbox", GLYPH_INBOX, text=True, status=False,
                             click=lambda: host.dispatch(["toggle", "inbox"]),
                             right=lambda: host.dispatch(["open", "messages"]))
        self.reveal = Gtk.Revealer(child=self.module, transition_type=Gtk.RevealerTransitionType.SLIDE_LEFT,
                                   transition_duration=SLIDE_MS, visible=False)
        # hidden once slid away, or the bar's spacing would stay on both sides of nothing
        self.reveal.connect("notify::child-revealed", lambda r, _p: r.set_visible(r.get_reveal_child()
                                                                                  or r.get_child_revealed()))
        self.unread = 0

    def show(self, view: tuple) -> None:
        on, unread, state, tooltip = view
        if on:
            self.reveal.set_visible(True)
        self.reveal.set_reveal_child(on)
        self.module.set(GLYPH_INBOX, tooltip, state=(state,), text=str(unread) if unread else "")
        self.module.text.set_visible(bool(unread))
        if unread > self.unread and self.module.get_mapped():
            self.module.nudge.pop()  # one more waits: the icon says so once
        self.unread = unread


class Feed:
    """The daemons' unread counts, for every bar's icon."""

    def __init__(self, bar_panel):
        self.bar_panel = bar_panel
        self.services = Services.shared()
        self.services.watch(self.on_change)
        self.last = None
        self.call = CallCard(bar_panel.host)
        self.recent: dict[str, list[dict]] = {}  # service name -> its latest chats
        self.recent_timers: dict[str, int] = {}
        GLib.idle_add(self.load_panel)

    def load_panel(self) -> bool:
        """Load (not build) the inbox panel: its CSS is the call card's too."""
        self.bar_panel.host.panel("inbox")
        return GLib.SOURCE_REMOVE

    def on_change(self, service, what, args) -> None:
        if what in ("added", "removed", "props"):
            self.refresh()
            self.show_call(service, what == "removed")
            if what == "removed":
                self.recent.pop(service.name, None)
            elif service.state == CONNECTED and service.name not in self.recent:
                self.recent[service.name] = []
                self.ask_recent(service)
        elif what in ("ChatChanged", "History"):
            self.ask_recent(service, RECENT_SETTLE_MS)
        elif what == "CallReaction":  # someone in a group call reacted
            if self.bar_panel.visible:
                self.call.reaction(service, *args)
        elif what == "Open" and self.bar_panel.visible:  # a notification was clicked: that chat, in the peek panel
            self.bar_panel.host.dispatch(["open", "inbox", service.name, args[0]])

    def show_call(self, service, gone: bool = False) -> None:
        """The service's call on the card; none while the bars are hidden (another shell is in charge)."""
        shown = self.bar_panel.visible and not gone
        self.call.show(service, service.props.get("Call", {}) if shown else {})

    def bars_shown(self) -> None:
        for service in self.services.list:
            self.show_call(service)

    def ask_recent(self, service, after_ms: int = 0) -> None:
        """Fetch the service's latest chats (after a burst of changes has settled)."""
        if service.name in self.recent_timers:
            return

        def ask():
            self.recent_timers.pop(service.name, None)
            if service.state == CONNECTED:
                service.chats(lambda rows: self.recent.__setitem__(service.name, rows), limit=RECENT)
            return GLib.SOURCE_REMOVE
        self.recent_timers[service.name] = GLib.timeout_add(after_ms, ask)

    def view(self) -> tuple:
        services = self.services.list
        unread = self.services.unread
        lines = []
        for s in services:
            if s.state == CONNECTED:
                lines.append(f"{s.name}: {s.unread} unread" if s.unread else f"{s.name}: nothing unread")
            elif s.state in WAITING:
                lines.append(f"{s.name}: waiting to be linked")
            elif s.state == LOGGED_OUT:
                lines.append(f"{s.name}: signed out")
            else:
                lines.append(f"{s.name}: connecting")
        away = bool(services) and not any(s.state == CONNECTED for s in services)
        state = "away" if away else ("unread" if unread else "quiet")
        return bool(services), unread, state, "\n".join(lines)

    def refresh(self, only=None) -> None:
        view = self.view()
        if only is None and view == self.last:
            return
        self.last = view
        for bar in self.bar_panel.each(only):
            bar.inbox.show(view)
