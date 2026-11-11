"""The calendar panel: hangs under the bar's left end and grows out of the clock."""

import calendar
import datetime as dt
import time

from gi.repository import Gtk

from mars_shell.panel import Panel
from mars_shell.panels.bar.panel import clock_span
from mars_shell.panels.launcher import timers
from mars_shell.panels.launcher.when import left_text
from mars_shell.shared.rows import GLYPH_BACK, GLYPH_NEXT, Group, Row, box, label
from mars_shell.shared.tokens import PILL, SLIDE_MS, TERTIARY_ALPHA
from mars_shell.shared.window import GAP, popover

WIDTH = 300
CELL = 32      # px, a day's circle
WEEKS = 6      # rows the month always takes, so the card keeps its height month to month
ARMED_S = 3    # an x clicked once waits this long for the second click
GLYPH_CLOSE = "\U000F0156"
WEEKDAYS = ("M", "T", "W", "T", "F", "S", "S")

CSS = f"""
.monthbar {{ margin: 2px 2px 8px 10px; min-height: 28px; }}
.monthbar button.pill {{ margin-right: 4px; }}
.month {{ margin: 0 2px 4px; }}
.weekday {{ min-height: 22px; }}
.day {{ min-width: {CELL}px; min-height: {CELL}px; border-radius: {PILL}px; }}
.day.other {{ color: alpha(@fg, {TERTIARY_ALPHA}); }}
.day.today {{ background-color: @fg; color: @bg; font-weight: 600; }}
.timers .header {{ margin-top: 10px; }}
"""


class CalendarPanel(Panel):
    name = "calendar"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.shown_month = (0, 0)  # (year, month) on screen
        self.today = None
        self.listed = None         # ids of the timers the rows are for, in order
        self.rows = {}             # timer id -> its Row
        self.armed = None          # (timer id, until): its x was clicked once
        self.read = (None, [])     # (timers.json's stat, its entries): read again only when it changes

    # ── building ──

    def build(self):
        card = box(True, "glass", "padded", width_request=WIDTH)
        popover(self, card, side="start")

        bar = box(False, "monthbar")
        self.title = label("", "title", hexpand=True, valign=Gtk.Align.CENTER)
        bar.append(self.title)
        self.back_today = Gtk.Button(label="Today", css_classes=["pill"], valign=Gtk.Align.CENTER, visible=False)
        self.back_today.connect("clicked", lambda _b: self.go_today())
        bar.append(self.back_today)
        for glyph, step in ((GLYPH_BACK, -1), (GLYPH_NEXT, 1)):
            button = Gtk.Button(child=label(glyph, xalign=0.5), css_classes=["icon"], valign=Gtk.Align.CENTER)
            button.connect("clicked", lambda _b, s=step: self.step(s))
            bar.append(button)
        card.append(bar)

        # two grids taking turns, so a month slides in over the last one
        self.months = Gtk.Stack(css_classes=["month"], transition_duration=SLIDE_MS)
        self.grids = [self.build_grid() for _ in range(2)]
        for i, (grid, _cells, _weeks) in enumerate(self.grids):
            self.months.add_named(grid, str(i))
        scroll = Gtk.EventControllerScroll(
            flags=Gtk.EventControllerScrollFlags.VERTICAL | Gtk.EventControllerScrollFlags.DISCRETE)
        scroll.connect("scroll", lambda _c, _dx, dy: self.step(1 if dy > 0 else -1) if dy else None)
        self.months.add_controller(scroll)
        card.append(self.months)

        self.timer_box = box(True, "timers")
        self.timer_box.append(label("Timers & Reminders", "header"))
        self.group = Group(self.timer_box)
        self.none = label("None set. Type “timer 10m” or “remind me at 5 to …” in the launcher.", "footer",
                          wrap=True, max_width_chars=36)
        self.timer_box.append(self.none)
        card.append(self.timer_box)

    def build_grid(self):
        """A month's grid: the weekdays over 6 weeks of days, each week's number at its left."""
        grid = Gtk.Grid(column_homogeneous=True)
        grid.attach(label("", "caption", "weekday"), 0, 0, 1, 1)
        for col, name in enumerate(WEEKDAYS, 1):
            grid.attach(label(name, "caption", "weekday", xalign=0.5), col, 0, 1, 1)
        cells, weeks = [], []
        for row in range(1, WEEKS + 1):
            week = label("", "caption", "num", xalign=0.5)
            grid.attach(week, 0, row, 1, 1)
            weeks.append(week)
            for col in range(1, 8):
                day = label("", "day", "num", xalign=0.5, halign=Gtk.Align.CENTER)
                grid.attach(day, col, row, 1, 1)
                cells.append(day)
        return grid, cells, weeks

    # ── open and close ──

    def on_show(self, args):
        span = clock_span()
        if span:  # grows out of the clock
            self.presence.origin = (min(1.0, max(0.0, (span[0] + span[1] / 2 - GAP) / WIDTH)), 0.0)
        self.today = dt.date.today()
        self.show_month(self.today.year, self.today.month, slide=0)
        self.armed = None
        self.refresh_timers()
        self.every(1000, self.tick)

    def on_hide(self):
        self.group.clear()
        self.rows.clear()
        self.listed = None

    def on_key(self, name, _state):
        steps = {"Left": -1, "Page_Up": -1, "Right": 1, "Page_Down": 1}
        if name in steps:
            self.step(steps[name])
        elif name == "Home":
            self.go_today()
        else:
            return False
        return True

    def tick(self):
        if dt.date.today() != self.today:  # past midnight while open
            on_today = self.shown_month == (self.today.year, self.today.month)
            self.today = dt.date.today()
            self.show_month(*((self.today.year, self.today.month) if on_today else self.shown_month), slide=0)
        self.refresh_timers()

    # ── the month ──

    def step(self, months: int):
        year, month = divmod(self.shown_month[0] * 12 + self.shown_month[1] - 1 + months, 12)
        self.show_month(year, month + 1, slide=months)

    def go_today(self):
        target = (self.today.year, self.today.month)
        if target != self.shown_month:
            self.show_month(*target, slide=1 if target > self.shown_month else -1)

    def show_month(self, year: int, month: int, slide: int):
        """Draw the month on the hidden grid and bring it in: from the right going forward
        (slide > 0), from the left going back, at once for 0."""
        self.shown_month = (year, month)
        current = self.months.get_visible_child_name()
        name = "1" if current == "0" else "0"
        _grid, cells, weeks = self.grids[int(name)]
        days = [d for week in calendar.Calendar().monthdatescalendar(year, month) for d in week]
        while len(days) < WEEKS * 7:  # a short month: the next week or two, greyed
            days += [days[-1] + dt.timedelta(days=i) for i in range(1, 8)]
        for cell, day in zip(cells, days):
            cell.set_label(str(day.day))
            cell.set_css_classes(["day", "num"] + ["other"] * (day.month != month) + ["today"] * (day == self.today))
        for i, week in enumerate(weeks):
            week.set_label(str(days[i * 7].isocalendar().week))
        self.title.set_label(dt.date(year, month, 1).strftime("%B %Y"))
        self.back_today.set_visible((year, month) != (self.today.year, self.today.month))
        transition = (Gtk.StackTransitionType.NONE if not slide else
                      Gtk.StackTransitionType.SLIDE_LEFT if slide > 0 else Gtk.StackTransitionType.SLIDE_RIGHT)
        self.months.set_visible_child_full(name, transition)

    # ── timers and reminders ──

    def refresh_timers(self):
        now = time.time()
        entries = self.load_timers()
        ids = [e["id"] for e in entries]
        if self.armed and (self.armed[1] < now or self.armed[0] not in ids):
            self.armed = None
        if ids != self.listed:
            self.listed = ids
            self.group.clear()
            self.rows.clear()
            for e in entries:
                cancel = Gtk.Button(child=label(GLYPH_CLOSE, xalign=0.5), css_classes=["icon"],
                                    tooltip_text="Cancel")
                cancel.connect("clicked", lambda _b, tid=e["id"]: self.on_cancel(tid))
                row = Row(timers.title(e), lead=timers.GLYPH_TIMER if e["kind"] == "timer" else timers.GLYPH_REMINDER,
                          lead_cls="badge", sub="", trail=cancel)
                row.sub.add_css_class("num")
                self.rows[e["id"]] = row
                self.group.add(row.widget)
        self.group.box.set_visible(bool(entries))
        self.none.set_visible(not entries)
        for e in entries:
            row = self.rows[e["id"]]
            armed = self.armed and self.armed[0] == e["id"]
            if armed:
                row.sub.set_label("Click × again to cancel")
                row.widget.add_css_class("pending")
            else:
                row.sub.set_label(f"{countdown(e['due'] - now)} left · rings {timers.rings_text(e['due'], now)}")
                row.widget.remove_css_class("pending")

    def load_timers(self) -> list[dict]:
        """The timers, soonest first; a stat each second, the file read only when it changed."""
        try:
            st = timers.STATE.stat()
            key = (st.st_mtime_ns, st.st_size, st.st_ino)
        except OSError:
            key = None
        if key != self.read[0]:
            self.read = (key, sorted(timers.load(), key=lambda e: e["due"]) if key else [])
        return self.read[1]

    def on_cancel(self, tid: str):
        if self.armed and self.armed[0] == tid:
            self.armed = None
            timers.cancel(tid)
        else:
            self.armed = (tid, time.time() + ARMED_S)
        self.refresh_timers()


def countdown(secs: float) -> str:
    """Under an hour, to the second (the panel ticks each second): 9:05. Longer: 1 h 30 min."""
    secs = max(0, int(secs + 0.999))
    return f"{secs // 60}:{secs % 60:02d}" if secs < 3600 else left_text(secs)
