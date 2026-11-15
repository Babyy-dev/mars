"""The Claude panel: every Claude Code session running here, what needs you first. It grows
out of the bar's Claude icon.

  asking      a permission or a question, the longest waiting first     orange, its badge
  finished    done with its turn, and you haven't looked yet            orange, a check
  working     busy, the latest first                                    Claude's own spinner, orange, before its step
  done        finished and seen, the latest first

A row is the session's title (yours, or the one Claude gave it), what it's doing for how
long: its last step ("Run the tests"), what it wants to do or asks, or that it's done (and
its folder, when they're not all in one), beside the icon of where it runs.
Click (or its number key, or Enter for the first) goes to it, in VS Code to that chat's
tab, in a terminal to its window, and counts it as seen. Right-click marks it seen where
it is; Clear marks every finished one seen. Hovering shows your last message to it.

Its Clawd plays while it's open (clawd.py): walks while one works, waves while one asks,
jumps as one finishes, blinks and glances at the list when all is quiet, and sleeps over
"No sessions running". While open it follows the sessions as they change, and each one's steps as it takes them;
the times move on every half minute.
Closed, it holds nothing but its widgets: the rows are dropped.

Under the list, a switch keeps Claude working through the next lid close, once (awake.py):
it turns itself off when the lid opens.

It also owns the pop-up for a session that asks (popup.py), so the bar loads it (not
builds it) at startup; opening it puts that pop-up away.
"""

import time

from gi.repository import Gio, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.glyphs import GLYPH_LAPTOP
from mars_shell.shared.motion import Grow
from mars_shell.shared.rows import Group, Row, box, label
from mars_shell.shared.spinner import GlyphSpinner
from mars_shell.shared.tokens import QUIET_ALPHA, STATE_MS, TERTIARY_ALPHA
from mars_shell.shared.window import popover

from .awake import LID_ARMED, arm_lid, lid_armed
from .clawd import Clawd
from .jump import app_icon, jump
from .popup import Popup
from .sessions import BUSY, IDLE, WAITING, Sessions, state_text

WIDTH = 340
LIST_MAX = 430        # px: more sessions than fit scroll
TICK_MS = 30_000      # the times ("4 min") move on
MISSED_MS = 2500      # how long a row says its window wasn't found
PROMPT_MAX = 280      # characters of your last message in a row's tooltip
LID_OFF_SUB = "Only for the next close"
LID_ON_SUB = "On · sleeps once Claude is done"
GLYPH_PERMISSION = "\U000F0BC4"  # a shield with a key
GLYPH_QUESTION = "\U000F1738"    # a speech bubble with a question mark
GLYPH_FINISHED = "\U000F012C"    # a check
# Claude Code's own "working" mark (its VS Code chat, 2.1): out and back, 120 ms a frame,
# in monospace (these are the fonts that resolves to per glyph), 1.5x its text, #D97757
WORKING_FRAMES = list("·✢*✶✻✽") + list("✽✻✶*✢·")
WORKING_FONT = "'Noto Sans Mono', 'Adwaita Mono', 'Noto Sans Mono CJK KR', monospace"
WORKING_COLOR = "#D97757"
WORKING_SPREAD = 7    # frames between one working row's mark and the next (coprime with 12)

CSS = f"""
.hero {{ margin: 4px 4px 12px 8px; }}
.hero clawd {{ margin-right: 12px; color: @fg; transition: color {STATE_MS}ms; }}
.hero.quiet clawd {{ color: alpha(@fg, {TERTIARY_ALPHA}); }}
.hero.needs clawd {{ color: @orange; }}
.row.needs .sub {{ color: @orange; }}
.row spinner.glyphs {{ color: {WORKING_COLOR}; font-family: {WORKING_FONT}; }}
.vacant {{ min-height: 120px; }}
.lid {{ margin-top: 8px; }}
.vacant clawd {{ color: alpha(@fg, {QUIET_ALPHA}); margin-bottom: 12px; }}
/* the pop-up (popup.py): its own layer, styled from here */
.popup .hero {{ margin: 2px 4px 10px 8px; }}
.popup .actions {{ margin-top: 10px; }}
"""


class ClaudePanel(Panel):
    name = "claude"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.sessions = Sessions.shared()
        self.sessions.watch(self.on_change)
        self.rows: list[tuple] = []   # (session, Row) in the order shown
        self.shape = None             # what the rows were built for
        self.one_place = False        # all in one folder: the header says it, not each row
        self.asked = (self.sessions.asked, self.sessions.questions)  # (Clawd jumps, waves)
        self.popup = Popup(host, self.sessions, lambda: self.shown)  # (popup.py)
        notes = host.panel("notifications")  # what Claude Code says by notification, it says
        if notes is not None and hasattr(notes, "quiet"):
            notes.quiet(self.popup.covers)

    # ── building ──

    def build(self):
        outer = box(True, "glass", "padded", width_request=WIDTH)
        popover(self, outer, side="start")

        self.hero = box(False, "hero")
        self.clawd = Clawd(20, lively=True, valign=Gtk.Align.CENTER)
        self.hero.append(self.clawd)
        words = box(True, valign=Gtk.Align.CENTER, hexpand=True)
        words.append(label("Claude", "headline"))
        self.summary = label("", "sub")
        words.append(self.summary)
        self.hero.append(words)
        self.clear = Gtk.Button(label="Clear", css_classes=["plain"], valign=Gtk.Align.CENTER,
                                tooltip_text="Mark the finished ones as seen")
        self.clear.connect("clicked", lambda _b: self.sessions.mark_seen(*self.sessions.list))
        self.hero.append(self.clear)
        outer.append(self.hero)

        body = box(True)
        self.group = Group(body)
        self.vacant = box(True, "group", "vacant", valign=Gtk.Align.FILL)
        inner = box(True, vexpand=True, valign=Gtk.Align.CENTER)
        sleeper = Clawd(24, lively=True, headroom=1.1, halign=Gtk.Align.CENTER)
        sleeper.set_mode("sleeping")
        inner.append(sleeper)
        inner.append(label("No sessions running", "sub", xalign=0.5))
        self.vacant.append(inner)
        body.append(self.vacant)
        scroller = Gtk.ScrolledWindow(child=body, propagate_natural_height=True, max_content_height=LIST_MAX,
                                      hscrollbar_policy=Gtk.PolicyType.NEVER)
        outer.append(Grow(scroller))

        lid = box(True, "lid")
        self.lid_switch = Gtk.Switch(valign=Gtk.Align.CENTER)
        self.lid_switch.connect("state-set", lambda _w, on: arm_lid(on) or False)
        self.lid_row = Row("Keep working with the lid closed", lead=GLYPH_LAPTOP, sub="", extra=self.lid_switch)
        Group(lid).add(self.lid_row.widget)
        outer.append(lid)
        self.lid_watch = Gio.File.new_for_path(str(LID_ARMED)).monitor_file(Gio.FileMonitorFlags.NONE, None)
        self.lid_watch.connect("changed", lambda *_a: self.show_lid())
        self.show_lid()

    # ── open and close ──

    def on_show(self, args):
        self.popup.later()  # this lists them all
        self.sessions.track(True)
        self.render(force=True)
        self.every(TICK_MS, self.render)

    def on_hide(self):
        self.sessions.track(False)
        self.group.clear()
        self.rows = []
        self.shape = None

    def on_change(self):
        s = self.sessions
        self.popup.update()
        if self.shown:
            self.render()
            if s.asked > self.asked[0]:
                self.clawd.wave() if s.questions > self.asked[1] else self.clawd.hop()
        self.asked = (s.asked, s.questions)

    def on_key(self, name, _state):
        if name in ("Return", "KP_Enter"):
            n = 0
        elif len(name) == 1 and name.isdigit() and name != "0":
            n = int(name) - 1
        else:
            return False
        if n < len(self.rows):
            self.go(*self.rows[n])
        return True

    # ── the rows ──

    def render(self, force: bool = False) -> None:
        sessions = self.sessions.list
        now = time.time()
        self.one_place = len({s.cwd for s in sessions}) == 1 and len(sessions) > 1
        shape = [(s.pid, s.status, s.waiting_for, s.unseen, self.one_place) for s in sessions]
        if force or shape != self.shape:
            self.build_rows(sessions)
            self.shape = shape
        else:  # same rows: only the times (and titles) move on
            for (_old, row), s in zip(self.rows, sessions):
                self.fill(row, s, now)
            self.rows = [(s, row) for (_old, row), s in zip(self.rows, sessions)]
        self.show_summary()

    def build_rows(self, sessions) -> None:
        self.group.clear()
        self.rows = []
        now = time.time()
        working = 0
        for i, s in enumerate(sessions):
            mark = None
            if self.working(s):
                mark = GlyphSpinner(WORKING_FRAMES, spinning=True, start=working * WORKING_SPREAD)
                working += 1
            row = Row("", icon=app_icon(s), sub="", size="tall", trail=self.trail(s), sub_lead=mark,
                      on_click=lambda i=i: self.go(*self.rows[i]) if i < len(self.rows) else None)
            if s.needs_you:
                row.widget.add_css_class("needs")
            if s.unseen:
                seen = Gtk.GestureClick(button=3)
                seen.connect("released", lambda *_a, s=s: self.sessions.mark_seen(s))
                row.widget.add_controller(seen)
            self.fill(row, s, now)
            self.group.add(row.widget, indent=True)
            self.rows.append((s, row))
        self.group.box.set_visible(bool(sessions))
        self.vacant.set_visible(not sessions)

    def fill(self, row: Row, s, now: float) -> None:
        title, prompt, doing = self.sessions.info(s)
        row.title.set_label(title)
        state = state_text(s, now, doing if s.status != IDLE else "")
        # the folder, unless the header says it, or the title is the folder already (no title yet)
        bare = self.one_place or title == s.project
        row.sub.set_label(state[0].upper() + state[1:] if bare else f"{s.project} · {state}")
        tip = " ".join(prompt.split())
        if len(tip) > PROMPT_MAX:
            tip = tip[:PROMPT_MAX - 1].rstrip() + "…"
        row.widget.set_tooltip_text(f"You: “{tip}”" if tip else None)

    def trail(self, s) -> Gtk.Widget | None:
        if s.status == WAITING:
            permission = s.waiting_for == "permission prompt"
            return label(GLYPH_PERMISSION if permission else GLYPH_QUESTION, "badge", "attention", xalign=0.5,
                         tooltip_text="Wants permission" if permission else "Has a question")
        if s.unseen:
            return label(GLYPH_FINISHED, "badge", "attention", xalign=0.5,
                         tooltip_text="Finished · right-click to mark it seen")
        return None

    @staticmethod
    def working(s) -> bool:
        """Busy, and nothing to show in its place (its trail is the badge for one that needs you)."""
        return s.status == BUSY and not s.unseen

    def show_summary(self) -> None:
        n = len(self.sessions.list)
        needing, busy = self.sessions.needing(), self.sessions.count(BUSY)
        parts = [f"{n} session" + ("s" if n != 1 else "")] if n else ["Claude Code"]
        if self.one_place:
            parts[0] += f" in {self.sessions.list[0].project}"
        if needing:
            parts.append(f"{needing} need{'s' if needing == 1 else ''} you")
        if busy:
            parts.append(f"{busy} working")
        self.summary.set_label(" · ".join(parts))
        state = "needs" if needing else ("working" if busy else "quiet")
        for cls in ("needs", "working", "quiet"):
            (self.hero.add_css_class if cls == state else self.hero.remove_css_class)(cls)
        self.clawd.set_mode(state)
        self.clear.set_visible(any(s.unseen for s in self.sessions.list))

    def show_lid(self) -> None:
        on = lid_armed()
        if self.lid_switch.get_active() != on:
            self.lid_switch.set_active(on)
        self.lid_row.sub.set_label(LID_ON_SUB if on else LID_OFF_SUB)

    def go(self, s, row: Row) -> None:
        title, _ = self.sessions.title(s)
        if jump(s, title):
            self.sessions.mark_seen(s)
            self.hide()
            return
        row.sub.set_label("Its window wasn't found")
        self.once(MISSED_MS, lambda: self.render(force=True))
