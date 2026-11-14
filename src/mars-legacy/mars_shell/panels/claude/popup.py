"""The pop-up when a Claude session stops for you: it asks for a permission or asks a
question. It hangs under the bar's Clawd and comes in on the shared entrance (Presence),
as the panels do, and the Clawd on it waves.

    [Clawd]  Claude
             Needs you
    ┌──────────────────────────────────────┐
    │ [code]  Fix the flaky login test      │
    │         atlas-api · wants to push ... │
    └──────────────────────────────────────┘
                               [Later] [Open]

Several at once: one card, a row each ("2 sessions need you"). A row (or Open, for the
first) goes to that session; Later puts them all off. Either way the card goes, and the
bar's Clawd stays orange until they're answered. It has no timeout: it's waiting on you,
so it doesn't vanish while you're away. Answered, a session leaves it by itself.

It doesn't pop up for a chat you're looking at (in VS Code: its tab is the focused
window's active one), while something is fullscreen, or while the Claude panel is open
(that lists them already); a finished turn gets none
(the bar's Clawd hops for that); and what was already asking when the host started is
left to the bar. Each ask pops up once: a waiting spell is (session id, when it began).

Its own layer, keyboard-less, so typing never stops for it, and only the card takes
clicks. Under any notification toasts, not over them. Built on the first ask; while it's
away it holds no rows and its Clawd is still (unmapped: no timers).

Claude Code may say the same through a notification of its own (Ghostty sends a
terminal's; "Claude needs your permission to use Bash"): covers() tells the notification
center to let it go when this has it already, on the card, or put aside because you're
looking at that chat or at the panel. Not while something is fullscreen (this kept away
then; the notification is the center's call), and not for anything else Claude Code
says ("Claude is waiting for your input": a finished turn, which this doesn't show)."""

import re

from gi.repository import GLib, Gtk

from mars_shell.shared.motion import Presence, press
from mars_shell.shared.rows import Group, Row, box, label
from mars_shell.shared.tokens import SHADOW_PACKED_ROOM
from mars_shell.shared.window import BAR_HEIGHT, GAP, LIFT, clicks_only_on, hang, layer_window, set_margin

from .clawd import Clawd
from .jump import LOOKING, app_icon, in_view, jump
from .sessions import WAITING, state_text

WIDTH = 320
WAVE_AFTER_MS = 320  # Clawd waves once the card is in (while it enters it's a still picture)
MISSED_MS = 2500     # how long a row says its window wasn't found
# Claude Code's notification when it asks (its own words, 2.1): "Claude needs your
# permission to use Bash", "... needs your input"
ASKING = re.compile(r"\bClaude needs your (permission|input)\b")


def spell(s) -> tuple:
    return s.id, s.since


class Popup:
    name = "claude"  # hang() puts it under the bar icon that opens this panel

    def __init__(self, host, sessions, panel_open):
        self.host = host
        self.sessions = sessions
        self.panel_open = panel_open  # () -> bool
        # waiting spells already dealt with (shown, put off, or seen where they are)
        self.spells = {spell(s) for s in sessions.list if s.status == WAITING}
        self.on: set = set()          # ... of them, those on the card
        self.covered: set = set()     # ... those you know of (on the card, or in front of you)
        self.rows: dict = {}          # spell -> its Row, while up
        self.first = None             # the longest waiting (Open)
        self.up = False
        self.win = self.presence = None
        self.waving = 0

    # ── what's on it ──

    def update(self) -> None:
        """After every change to the sessions: new asks come up, answered ones go."""
        asking = [s for s in self.sessions.list if s.status == WAITING]
        live = {spell(s) for s in asking}
        self.spells &= live
        self.on &= live
        self.covered &= live
        arrived = False
        for s in asking:
            if spell(s) in self.spells:
                continue
            self.spells.add(spell(s))
            if self.panel_open():
                self.covered.add(spell(s))
                continue  # it lists them
            seen = in_view(s, self.sessions.title(s)[0])
            if seen:
                if seen == LOOKING:
                    self.covered.add(spell(s))
                continue  # you're looking at it already, or at a film
            self.on.add(spell(s))
            self.covered.add(spell(s))
            arrived = True
        self.render([s for s in asking if spell(s) in self.on], arrived)

    def covers(self, note) -> bool | None:
        """For the notification center (its quiet()): whether this notification is Claude
        Code asking about a session this has covered already. None: it's Claude Code asking,
        but not about one of those yet (its status file may come in just after, so the
        center asks once more a moment later)."""
        who = f"{note.app_id} {note.app}".lower()
        if "ghostty" in who:
            vscode = False
        elif "vscode" in who or "visual studio code" in who or note.app_id.lower() in ("code", "code-oss"):
            vscode = True
        else:
            return False
        if not ASKING.search(f"{note.summary} {note.body}"):
            return False
        if any(spell(s) in self.covered for s in self.sessions.list
               if s.status == WAITING and s.vscode == vscode):
            return True
        return None

    def later(self) -> None:
        """Put them all off (Later, or the panel opening)."""
        self.on.clear()
        self.render([], False)

    def open(self, s) -> None:
        if jump(s, self.sessions.title(s)[0]):
            self.on.discard(spell(s))
            self.render([x for x in self.sessions.list if x.status == WAITING and spell(x) in self.on], False)
            return
        row = self.rows.get(spell(s))
        if row is not None:
            row.sub.set_label("Its window wasn't found")
            def back():
                self.fill(row, s)
                return GLib.SOURCE_REMOVE
            GLib.timeout_add(MISSED_MS, back)

    def render(self, showing: list, arrived: bool) -> None:
        if not showing:
            self.leave()
            return
        self.build()
        if [spell(s) for s in showing] != list(self.rows):
            self.group.clear()
            self.rows = {}
            for s in showing:
                row = Row("", icon=app_icon(s), sub="", size="tall", on_click=lambda s=s: self.open(s))
                row.widget.add_css_class("needs")
                for text in (row.title, row.sub):  # cut to the card's width, not widening it
                    text.set_max_width_chars(1)
                self.fill(row, s)
                self.group.add(row.widget, indent=True)
                self.rows[spell(s)] = row
        n = len(showing)
        self.summary.set_label("Needs you" if n == 1 else f"{n} sessions need you")
        self.first = showing[0]
        self.place()
        if not self.up:
            self.up = True
            self.win.present()
            self.presence.enter()
            self.cancel_wave()
            self.waving = GLib.timeout_add(WAVE_AFTER_MS, self.wave)
        elif arrived:
            self.clawd.wave()

    def fill(self, row: Row, s) -> None:
        title, _prompt, doing = self.sessions.info(s)
        row.title.set_label(title)
        state = state_text(s, doing=doing, timed=False)
        # (the folder, unless the title is the folder already: no title yet)
        row.sub.set_label(state[0].upper() + state[1:] if title == s.project else f"{s.project} · {state}")

    # ── the card ──

    def build(self) -> None:
        if self.win is not None:
            return
        win = self.win = layer_window(self.host, "claude-popup", keyboard="none", anchors="tl")
        win.add_css_class("mars-claude")  # the claude panel's CSS styles it too
        self.card = box(True, "glass", "padded", "packed", "popup", width_request=WIDTH)

        hero = box(False, "hero", "needs")
        self.clawd = Clawd(18, valign=Gtk.Align.CENTER)
        self.clawd.set_mode("needs")
        hero.append(self.clawd)
        words = box(True, valign=Gtk.Align.CENTER, hexpand=True)
        words.append(label("Claude", "headline"))
        self.summary = label("", "sub")
        words.append(self.summary)
        hero.append(words)
        self.card.append(hero)

        self.group = Group(self.card)

        actions = box(False, "actions", halign=Gtk.Align.END, spacing=6)
        later = Gtk.Button(label="Later", css_classes=["pill"], tooltip_text="Clawd stays orange until it's answered")
        later.connect("clicked", lambda _b: self.later())
        go = Gtk.Button(label="Open", css_classes=["pill"])
        go.connect("clicked", lambda _b: self.first and self.open(self.first))  # (None: leaving)
        actions.append(press(later))
        actions.append(press(go))
        self.card.append(actions)

        self.presence = Presence(self.card, origin=(0.0, 0.0), lift=LIFT)
        self.presence.set_properties(valign=Gtk.Align.START, margin_top=GAP)
        side, _top, bottom = SHADOW_PACKED_ROOM  # room for its shadow (hang() sets the left)
        root = Gtk.Box(margin_end=side, margin_bottom=bottom)
        root.append(self.presence)
        win.set_child(root)
        for size in ("notify::default-width", "notify::default-height"):
            win.connect(size, lambda *_a: GLib.idle_add(clicks_only_on, self.win, [self.card]))
        toasts = getattr(self.host.panels.get("notifications"), "toasts", None)
        if toasts is not None:  # toasts come and go above it: it moves down and back up
            for change in ("notify::visible", "notify::default-height"):
                toasts.win.connect(change, lambda *_a: self.up and self.place())

    def place(self) -> None:
        """Under the bar's Clawd (growing out of it), and under any notification toasts."""
        hang(self, False, (0.0, 0.0))
        notes = self.host.panels.get("notifications")
        toasts = getattr(notes, "toasts", None)
        below = toasts.win.get_height() if toasts and toasts.win.get_visible() else 0
        set_margin(self.win, "t", BAR_HEIGHT + below)
        GLib.idle_add(clicks_only_on, self.win, [self.card])

    def wave(self) -> bool:
        self.waving = 0
        self.clawd.wave()
        return GLib.SOURCE_REMOVE

    def cancel_wave(self) -> None:
        if self.waving:
            GLib.source_remove(self.waving)
            self.waving = 0

    def leave(self) -> None:
        if not self.up:
            return
        self.up = False
        self.cancel_wave()

        def gone():
            if self.up:  # back during its exit
                return
            self.win.set_visible(False)
            self.group.clear()
            self.rows = {}
            self.first = None

        self.presence.leave(gone)
