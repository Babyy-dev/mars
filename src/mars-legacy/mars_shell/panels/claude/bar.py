"""The bar's Claude icon, Clawd, beside the logo: there while any session runs, gone with
the last. No number: its colour says whether anything needs you, the panel says what.

  quiet       every session idle and seen: dim, a blink now and then
  working     one is busy: Clawd at full strength, shuffling its legs every few seconds
  needs you   one is asking (a permission, a question) or has finished and you haven't
              looked yet: Clawd goes orange; it jumps as one finishes, waves as one asks

It never moves for long: a few frames every several seconds (clawd.py). An icon that
keeps moving keeps the screen redrawing, on battery too.

Click: the sessions (the claude panel). Right-click: straight to the one at the top of
that list (what needs you most). The tooltip lists them.
"""

from gi.repository import GLib, Gtk

from mars_shell.shared.tokens import SLIDE_MS, STATE_MS, TERTIARY_ALPHA

from .awake import Awake
from .clawd import Clawd
from .jump import jump
from .sessions import BUSY, Sessions, first_line, state_text

CSS = f"""
.claude {{ padding: 0 4px; margin-left: 2px; }}  /* the same room each side as the clock gets */
.claude clawd {{ color: @fg; transition: color {STATE_MS}ms; }}
.claude.quiet clawd {{ color: alpha(@fg, {TERTIARY_ALPHA + 0.15}); }}
.claude.needs clawd {{ color: @orange; }}
"""


class Indicator:
    """The icon on one bar: a Module in a Revealer that slides it in."""

    def __init__(self, host, feed: "Feed"):
        from mars_shell.panels.bar.panel import Module  # (bar/panel.py imports this file)
        self.feed = feed
        self.clawd = Clawd(13)
        self.module = Module("claude", icon=self.clawd, status=False,
                             click=lambda: host.dispatch(["toggle", "claude"]), right=feed.go_top)
        self.module.set_has_tooltip(True)
        self.module.connect("query-tooltip", feed.tooltip)
        self.reveal = Gtk.Revealer(child=self.module, transition_type=Gtk.RevealerTransitionType.SLIDE_RIGHT,
                                   transition_duration=SLIDE_MS, visible=False)
        # hidden once slid away, or the bar's spacing would stay on both sides of nothing
        self.reveal.connect("notify::child-revealed", lambda r, _p: r.set_visible(r.get_reveal_child()
                                                                                  or r.get_child_revealed()))
        self.asked = feed.sessions.asked
        self.questions = feed.sessions.questions

    def show(self, view: tuple) -> None:
        on, state = view
        if on:
            self.reveal.set_visible(True)
        self.reveal.set_reveal_child(on)
        self.module.set(None, state=(state,))
        self.clawd.set_mode(state)
        sessions = self.feed.sessions
        if sessions.asked > self.asked:
            self.clawd.wave() if sessions.questions > self.questions else self.clawd.hop()
        self.asked, self.questions = sessions.asked, sessions.questions


class Feed:
    """The sessions, for every bar's icon."""

    def __init__(self, bar_panel):
        self.bar_panel = bar_panel
        self.sessions = Sessions.shared()
        self.sessions.watch(self.refresh)
        self.awake = Awake(self.sessions)  # the idle sleep waits for Claude at work
        GLib.idle_add(self.load_panel)

    def load_panel(self) -> bool:
        """Load (not build) the claude panel: it pops up for a session that asks."""
        self.bar_panel.host.panel("claude")
        return GLib.SOURCE_REMOVE

    def view(self) -> tuple:
        s = self.sessions
        state = "needs" if s.needing() else ("working" if s.count(BUSY) else "quiet")
        return bool(s.list), state

    def refresh(self, only=None) -> None:
        view = self.view()
        for bar in self.bar_panel.each(only):
            bar.claude.show(view)

    def go_top(self) -> None:
        if self.sessions.list:
            s = self.sessions.list[0]
            if jump(s, self.sessions.title(s)[0]):
                self.sessions.mark_seen(s)

    def tooltip(self, _widget, _x, _y, _kb, tooltip) -> bool:
        lines = []
        for s in self.sessions.list[:6]:
            title, _prompt = self.sessions.title(s)
            lines.append(f"{first_line(title, 40)} · {state_text(s, doing=self.sessions.doing(s))}")
        more = len(self.sessions.list) - len(lines)
        if more > 0:
            lines.append(f"and {more} more")
        if not lines:
            return False
        lines.append("Right-click: go to the first")
        tooltip.set_text("\n".join(lines))
        return True
