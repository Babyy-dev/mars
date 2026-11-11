"""The calendar panel: hangs under the bar's left end and grows out of the clock."""

import calendar
import datetime as dt
import threading
import time

from gi.repository import Gdk, GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.panels.bar.panel import clock_span
from mars_shell.panels.launcher import timers
from mars_shell.panels.launcher.when import left_text
from mars_shell.shared.rows import GLYPH_BACK, GLYPH_NEXT, Group, Pages, Row, box, label
from mars_shell.shared.spawn import launch
from mars_shell.shared.spinner import Spinner
from mars_shell.shared.tokens import CONTROL, HOVER_BARE, SELECTED, SLIDE_MS, SMALL, TERTIARY_ALPHA
from mars_shell.shared.window import GAP, popover

from . import events

WIDTH = 320
WEEKS = 6      # rows the month always takes, so the card keeps its height month to month
MARKS = 3      # most event marks under a day
ARMED_S = 3    # an x clicked once waits this long for the second click
SOON_S = 10 * 60   # Join turns into the primary button this long before a meeting
AGENDA_MAX = 260   # px: a longer day scrolls
GLYPH_CLOSE = "\U000F0156"
GLYPH_CALENDARS = "\U000F00F1"  # calendars, stacked
GLYPH_GOOGLE = "\U000F02AD"
GLYPH_OPEN = "\U000F03CC"       # opens elsewhere (the browser)
WEEKDAYS = ("M", "T", "W", "T", "F", "S", "S")
GOOGLE_SETTINGS = "https://calendar.google.com/calendar/r/settings"

CSS = f"""
.hero {{ margin: 4px 8px 10px; }}
.hero .display {{ margin-right: 12px; }}
.next {{ margin-bottom: 4px; }}
.monthbar {{ margin: 10px 2px 4px 8px; min-height: 28px; }}
.monthbar button.pill {{ margin-right: 4px; }}
.weekday {{ min-height: 22px; }}
button.cell {{ border-radius: {CONTROL}px; min-height: 40px; padding: 3px 0 4px; }}
button.cell:hover {{ background-color: alpha(@fg, {HOVER_BARE}); }}
button.cell.sel {{ background-color: alpha(@fg, {SELECTED}); }}
.cell .d {{ min-width: 24px; min-height: 24px; border-radius: {SMALL}px; }}
.cell.other .d {{ color: alpha(@fg, {TERTIARY_ALPHA}); }}
.cell.other .marks {{ opacity: 0.45; }}
.cell.today .d {{ background-color: @fg; color: @bg; font-weight: 600; }}
.mark {{ min-width: 18px; min-height: 3px; border-radius: 2px; }}
.row .lead.bar {{ min-width: 4px; min-height: 28px; padding: 0; margin: 0 22px 0 12px; border-radius: 2px; }}
.row.past {{ opacity: 0.5; }}
.agenda .header {{ margin-top: 12px; }}
.agenda .none {{ min-height: 48px; }}
.row .lead.dot {{ min-width: 10px; min-height: 10px; font-size: 1px; padding: 0; margin: 0 19px 0 9px; border-radius: 999px; }}
.adder {{ margin-top: 14px; }}
.adder button.primary {{ margin-left: 8px; }}
.adder spinner {{ margin-left: 10px; }}
.adder-error {{ margin: 6px 10px 0; }}
.helper {{ margin-top: 14px; }}
""" + "".join(f".c-{c} {{ background-color: @{c}; }}\n" for c in events.COLORS)


class CalendarPanel(Panel):
    name = "calendar"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.shown_month = (0, 0)  # (year, month) on screen
        self.today = None
        self.selected = None       # the day the agenda is for
        self.days = {}             # date -> [events.Event]
        self.fetched = None        # monotonic time of the last download, None: never this run
        self.loaded = False        # self.days has been read (from the cache at least)
        self.listed_at = 0         # the calendars file's mtime when last read
        self.gathering = False
        self.listed = None         # the agenda's items, by key, in order
        self.rows = {}             # key -> its Row
        self.armed = None          # (timer id, until): its x was clicked once
        self.armed_cal = None      # (calendar link, until): the same, for a calendar
        self.adding = False        # a link being checked
        self.awaiting_link = False # sent to Google for a link: look on the clipboard at the next open
        self.read = (None, [])     # (timers.json's stat, its entries): read again only when it changes

    # ── building ──

    def build(self):
        outer = box(True, "glass", "padded", width_request=WIDTH)
        popover(self, outer, side="start")
        self.pages = Pages(outer, "Calendar", self.back)
        card = self.pages.page("main")
        self.build_calendars(self.pages.page("calendars", "Calendars"))

        # today, big, and what's next
        hero = box(False, "hero")
        self.big_day = label("", "display", valign=Gtk.Align.CENTER)
        hero.append(self.big_day)
        words = box(True, valign=Gtk.Align.CENTER, hexpand=True)
        self.weekday = label("", "headline")
        self.week = label("", "sub")
        words.append(self.weekday)
        words.append(self.week)
        hero.append(words)
        manage = Gtk.Button(child=label(GLYPH_CALENDARS, xalign=0.5), css_classes=["icon"],
                            valign=Gtk.Align.CENTER, tooltip_text="Calendars")
        manage.connect("clicked", lambda _b: self.open_calendars())
        hero.append(manage)
        card.append(hero)
        self.next_box = box(True, "next")
        self.next_group = Group(self.next_box)
        self.next_row = None
        card.append(self.next_box)

        # the month
        bar = box(False, "monthbar")
        self.title = label("", "title", hexpand=True, valign=Gtk.Align.CENTER)
        bar.append(self.title)
        self.back_today = Gtk.Button(label="Today", css_classes=["pill"], valign=Gtk.Align.CENTER, visible=False)
        self.back_today.connect("clicked", lambda _b: self.select(self.today))
        bar.append(self.back_today)
        for glyph, step in ((GLYPH_BACK, -1), (GLYPH_NEXT, 1)):
            button = Gtk.Button(child=label(glyph, xalign=0.5), css_classes=["icon"], valign=Gtk.Align.CENTER)
            button.connect("clicked", lambda _b, s=step: self.step_month(s))
            bar.append(button)
        card.append(bar)

        # two grids taking turns, so a month slides in over the last one
        self.months = Gtk.Stack(transition_duration=SLIDE_MS)
        self.grids = [self.build_grid() for _ in range(2)]
        for i, (grid, _cells) in enumerate(self.grids):
            self.months.add_named(grid, str(i))
        scroll = Gtk.EventControllerScroll(
            flags=Gtk.EventControllerScrollFlags.VERTICAL | Gtk.EventControllerScrollFlags.DISCRETE)
        scroll.connect("scroll", lambda _c, _dx, dy: self.step_month(1 if dy > 0 else -1) if dy else None)
        self.months.add_controller(scroll)
        card.append(self.months)

        # the chosen day
        agenda = box(True, "agenda")
        self.day_title = label("", "header")
        agenda.append(self.day_title)
        list_box = box(True)
        self.group = Group(list_box)
        self.none = box(True, "group", "none")
        self.none.append(label("No events", "sub", xalign=0.5, vexpand=True, valign=Gtk.Align.CENTER))
        list_box.append(self.none)
        scroller = Gtk.ScrolledWindow(child=list_box, propagate_natural_height=True,
                                      max_content_height=AGENDA_MAX, hscrollbar_policy=Gtk.PolicyType.NEVER)
        agenda.append(scroller)
        card.append(agenda)

    def build_calendars(self, page):
        """The Calendars page: the ones shown, each removable, and a field to add one by its link."""
        self.cal_box = box(True)
        self.cal_group = Group(self.cal_box)
        page.append(self.cal_box)
        adder = box(False, "adder")
        self.add_entry = Gtk.Entry(css_classes=["field"], hexpand=True, placeholder_text="Paste a calendar link")
        self.add_entry.connect("activate", lambda _e: self.add_calendar())
        self.add_entry.connect("changed", lambda _e: self.adder_changed())
        adder.append(self.add_entry)
        self.add_spinner = Spinner(valign=Gtk.Align.CENTER, visible=False)
        adder.append(self.add_spinner)
        self.add_button = Gtk.Button(child=label("Add"), css_classes=["primary"], sensitive=False,
                                     valign=Gtk.Align.CENTER)
        self.add_button.connect("clicked", lambda _b: self.add_calendar())
        adder.append(self.add_button)
        page.append(adder)
        self.add_error = label("", "error", "adder-error", visible=False)
        page.append(self.add_error)
        helper = box(True, "helper")
        Group(helper).add(Row("Get the link from Google", lead=GLYPH_GOOGLE, lead_cls="badge",
                              sub="Secret address in iCal format", trail=label(GLYPH_OPEN, "minor"),
                              size="tall", on_click=self.get_link).widget)
        page.append(helper)

    def build_grid(self):
        """A month's grid: the weekdays over 6 weeks of days, each a number over its events' marks."""
        grid = Gtk.Grid(column_homogeneous=True)
        for col, name in enumerate(WEEKDAYS):
            grid.attach(label(name, "caption", "weekday", xalign=0.5), col, 0, 1, 1)
        cells = []
        for row in range(1, WEEKS + 1):
            for col in range(7):
                inner = box(True, spacing=3)
                number = label("", "d", "num", xalign=0.5, halign=Gtk.Align.CENTER)
                marks = box(True, "marks", spacing=2, halign=Gtk.Align.CENTER)
                inner.append(number)
                inner.append(marks)
                cell = Gtk.Button(child=inner, css_classes=["bare", "cell"], focusable=False)
                cell.day = None
                cell.connect("clicked", lambda c: self.select(c.day))
                grid.attach(cell, col, row, 1, 1)
                cells.append((cell, number, marks))
        return grid, cells

    # ── open and close ──

    def on_show(self, args):
        span = clock_span()
        if span:  # grows out of the clock
            self.presence.origin = (min(1.0, max(0.0, (span[0] + span[1] / 2 - GAP) / WIDTH)), 0.0)
        self.today = dt.date.today()
        self.armed = self.armed_cal = None
        self.pages.jump("main")
        self.show_hero()
        self.select(self.today, slide=0)
        self.gather()
        self.every(1000, self.tick)
        if self.awaiting_link:  # back from Google with the link copied: straight to adding it
            self.awaiting_link = False
            self.clipboard_link(lambda url: url and self.open_calendars(url))

    def on_hide(self):
        self.group.clear()
        self.rows.clear()
        self.listed = None

    def on_key(self, name, _state):
        if self.pages.current != "main":  # the field has the keys; Escape goes back
            if name == "Escape":
                self.back()
                return True
            return False
        days = {"Left": -1, "Right": 1, "Up": -7, "Down": 7}
        if name in days:
            self.select(self.selected + dt.timedelta(days=days[name]))
        elif name in ("Page_Up", "Page_Down"):
            self.step_month(-1 if name == "Page_Up" else 1)
        elif name == "Home":
            self.select(self.today)
        else:
            return False
        return True

    def tick(self):
        if dt.date.today() != self.today:  # past midnight while open
            was_today = self.selected == self.today
            self.today = dt.date.today()
            self.show_hero()
            self.show_month(*self.shown_month, slide=0)
            if was_today:
                self.select(self.today, slide=0)
        if self.armed_cal and self.armed_cal[1] < time.time():
            self.show_calendars()
        self.gather()
        self.show_next()
        self.show_agenda()

    # ── the calendars ──

    def gather(self):
        """Read the calendars on a thread: from the cache at first, and download them if
        they haven't been for REFRESH_S (or the list of them changed)."""
        try:
            listed = events.CONFIG.stat().st_mtime_ns
        except OSError:
            listed = None
        if listed != self.listed_at:
            self.listed_at, self.fetched, self.loaded = listed, None, False
        stale = self.fetched is None or time.monotonic() - self.fetched > events.REFRESH_S
        if self.gathering or (self.loaded and not stale):
            return
        self.gathering = True
        if stale:
            self.fetched = time.monotonic()

        first = not self.loaded

        def work():
            if first and stale:  # what the cache has, while the download runs
                GLib.idle_add(self.gathered, events.gather(fetch=False), False)
            GLib.idle_add(self.gathered, events.gather(fetch=stale), True)

        threading.Thread(target=work, name="calendar", daemon=True).start()

    def gathered(self, days, done):
        if done:
            self.gathering, self.loaded = False, True
        self.days = days
        if self.win and self.win.get_visible():
            self.show_month(*self.shown_month, slide=0)
            self.show_next()
            self.show_agenda()
        return False

    def reread(self):
        """The calendars file changed (here): read the events again from the cache."""
        try:
            self.listed_at = events.CONFIG.stat().st_mtime_ns
        except OSError:
            self.listed_at = None
        self.loaded = False
        self.gather()
        if not events.configured():
            self.days = {}
            self.show_month(*self.shown_month, slide=0)
            self.show_next()
            self.show_agenda()

    # ── the Calendars page ──

    def back(self):
        self.pages.go("main")
        self.show_next()

    def open_calendars(self, prefill: str | None = None):
        self.armed_cal = None
        self.show_calendars()
        self.add_error.set_visible(False)
        self.pages.go("calendars")
        self.add_entry.grab_focus()
        if prefill:
            self.add_entry.set_text(prefill)
            self.add_entry.set_position(-1)
        elif not self.add_entry.get_text():
            self.clipboard_link(lambda url: url and not self.add_entry.get_text() and self.add_entry.set_text(url))

    def show_calendars(self):
        cals = events.configured()
        if self.armed_cal and (self.armed_cal[1] < time.time() or all(c.url != self.armed_cal[0] for c in cals)):
            self.armed_cal = None
        self.cal_group.clear()
        for c in cals:
            remove = Gtk.Button(child=label(GLYPH_CLOSE, xalign=0.5), css_classes=["icon"], tooltip_text="Remove")
            remove.connect("clicked", lambda _b, url=c.url: self.on_remove(url))
            armed = self.armed_cal and self.armed_cal[0] == c.url
            row = Row(c.name, lead="", lead_cls="dot", sub="Click × again to remove" if armed else c.where,
                      trail=remove, size="tall")
            row.lead.add_css_class(f"c-{c.color}")
            if armed:
                row.widget.add_css_class("pending")
            self.cal_group.add(row.widget)
        self.cal_box.set_visible(bool(cals))

    def adder_changed(self):
        self.add_button.set_sensitive(bool(events.link(self.add_entry.get_text())) and not self.adding)
        self.add_error.set_visible(False)

    def add_calendar(self):
        url = events.link(self.add_entry.get_text())
        if not url or self.adding:
            return
        self.adding = True
        self.add_button.set_sensitive(False)
        self.add_spinner.set_visible(True)
        self.add_spinner.set_spinning(True)

        def work():
            try:
                GLib.idle_add(self.added, events.add(url), None)
            except ValueError as e:
                GLib.idle_add(self.added, None, str(e))

        threading.Thread(target=work, name="calendar-add", daemon=True).start()

    def added(self, cal, error):
        self.adding = False
        self.add_spinner.set_spinning(False)
        self.add_spinner.set_visible(False)
        if error:
            self.adder_changed()
            self.add_error.set_label(error)
            self.add_error.set_visible(True)
            return False
        self.add_entry.set_text("")
        self.fetched = time.monotonic()  # just downloaded
        self.reread()
        self.show_calendars()
        self.back()
        return False

    def on_remove(self, url: str):
        if self.armed_cal and self.armed_cal[0] == url:
            self.armed_cal = None
            events.remove(url)
            self.reread()
        else:
            self.armed_cal = (url, time.time() + ARMED_S)
        self.show_calendars()

    def get_link(self):
        """Google's settings in the browser; the link it gives is waiting at the next open."""
        launch("xdg-open", GOOGLE_SETTINGS)
        self.awaiting_link = True
        self.hide()

    def clipboard_link(self, then):
        """then(the clipboard's text as a calendar link, or None)."""
        def done(clip, res):
            try:
                text = clip.read_text_finish(res) or ""
            except GLib.Error:
                text = ""
            url = events.link(text)
            then(url if url and (".ics" in url or "/ical/" in url or text.strip().startswith("webcal")) else None)

        Gdk.Display.get_default().get_clipboard().read_text_async(None, done)

    # ── today, and what's next ──

    def show_hero(self):
        self.big_day.set_label(str(self.today.day))
        self.weekday.set_label(self.today.strftime("%A"))
        self.week.set_label(f"{self.today.strftime('%B')} · Week {self.today.isocalendar().week}")
        self.show_next()

    def show_next(self):
        """The event on now, or the next one today or tomorrow."""
        now = dt.datetime.now().astimezone()
        upcoming = (e for d in (self.today, self.today + dt.timedelta(days=1))
                    for e in self.days.get(d, ()) if not e.all_day and e.end > now)
        e = next(upcoming, None)
        if e is None:
            self.next_box.set_visible(False)
            self.next_row = None
            return
        if not self.next_row or self.next_row[0] != e.key:
            self.next_group.clear()
            row = self.event_row(e)
            self.next_group.add(row.widget)
            self.next_row = (e.key, row)
        row = self.next_row[1]
        secs = (e.start - now).total_seconds()
        span = f"{e.start:%H:%M} – {e.end:%H:%M}"
        if secs <= 0:
            row.sub.set_label(f"Now · {left_text((e.end - now).total_seconds())} left")
        elif e.start.date() == self.today:
            row.sub.set_label(f"In {left_text(secs)} · {span}")
        else:
            row.sub.set_label(f"Tomorrow · {span}")
        self.join_style(row, e, now)
        self.next_box.set_visible(True)

    # ── the month ──

    def step_month(self, months: int):
        year, month = divmod(self.shown_month[0] * 12 + self.shown_month[1] - 1 + months, 12)
        year, month = year, month + 1
        last = calendar.monthrange(year, month)[1]
        target = dt.date(year, month, 1) if (year, month) != (self.today.year, self.today.month) else self.today
        self.selected = target if target.day <= last else dt.date(year, month, last)
        self.show_month(year, month, slide=months)
        self.show_agenda()

    def select(self, day: dt.date, slide: int | None = None):
        """Choose a day: its month comes in if it isn't the one shown."""
        self.selected = day
        month = (day.year, day.month)
        if month != self.shown_month:
            self.show_month(*month, slide=(1 if month > self.shown_month else -1) if slide is None else slide)
        else:
            self.mark_selected()
        self.show_agenda()

    def show_month(self, year: int, month: int, slide: int):
        """Draw the month on the hidden grid and bring it in: from the right going forward
        (slide > 0), from the left going back, at once for 0."""
        self.shown_month = (year, month)
        current = self.months.get_visible_child_name()
        name = "1" if current == "0" else "0"
        _grid, cells = self.grids[int(name)]
        days = [d for week in calendar.Calendar().monthdatescalendar(year, month) for d in week]
        while len(days) < WEEKS * 7:  # a short month: the next week or two, greyed
            days += [days[-1] + dt.timedelta(days=i) for i in range(1, 8)]
        for (cell, number, marks), day in zip(cells, days):
            cell.day = day
            number.set_label(str(day.day))
            cell.set_css_classes(["bare", "cell"] + ["other"] * (day.month != month) + ["today"] * (day == self.today))
            while child := marks.get_first_child():
                marks.remove(child)
            for e in self.days.get(day, ())[:MARKS]:
                marks.append(Gtk.Box(css_classes=["mark", f"c-{e.color}"]))
        self.title.set_label(dt.date(year, month, 1).strftime("%B" if year == self.today.year else "%B %Y"))
        self.back_today.set_visible((year, month) != (self.today.year, self.today.month))
        transition = (Gtk.StackTransitionType.NONE if not slide else
                      Gtk.StackTransitionType.SLIDE_LEFT if slide > 0 else Gtk.StackTransitionType.SLIDE_RIGHT)
        self.months.set_visible_child_full(name, transition)
        self.mark_selected()

    def mark_selected(self):
        _grid, cells = self.grids[int(self.months.get_visible_child_name() or 0)]
        for cell, _number, _marks in cells:
            if cell.day == self.selected and self.selected != self.today:
                cell.add_css_class("sel")
            else:
                cell.remove_css_class("sel")

    # ── the chosen day: its events, and the timers and reminders ringing on it ──

    def show_agenda(self):
        day = self.selected
        delta = (day - self.today).days
        self.day_title.set_label("Today" if delta == 0 else "Tomorrow" if delta == 1 else
                                 "Yesterday" if delta == -1 else day.strftime("%A %-d %B"))
        now_t = time.time()
        now = dt.datetime.now().astimezone()
        if self.armed and self.armed[1] < now_t:
            self.armed = None
        items = [(e.start.timestamp() if not e.all_day else 0, e.key, e) for e in self.days.get(day, ())]
        items += [(t["due"], t["id"], t) for t in self.load_timers()
                  if dt.date.fromtimestamp(t["due"]) == day]
        items.sort(key=lambda i: i[0])
        keys = [k for _, k, _ in items]
        if keys != self.listed:
            self.listed = keys
            self.group.clear()
            self.rows.clear()
            for _, key, item in items:
                row = self.event_row(item) if isinstance(item, events.Event) else self.timer_row(item)
                self.rows[key] = row
                self.group.add(row.widget)
        self.group.box.set_visible(bool(items))
        self.none.set_visible(not items)
        for _, key, item in items:
            row = self.rows[key]
            if isinstance(item, events.Event):
                self.event_sub(row, item, now)
            else:
                self.timer_sub(row, item, now_t)

    def event_row(self, e: events.Event) -> Row:
        join = None
        if e.link:
            join = Gtk.Button(label="Join", css_classes=["pill"])
            join.connect("clicked", lambda _b, link=e.link: self.join(link))
        row = Row(e.title, lead="", lead_cls=f"bar", sub="", trail=join, size="tall")
        row.lead.add_css_class(f"c-{e.color}")
        row.sub.add_css_class("num")
        row.join = join
        return row

    def event_sub(self, row: Row, e: events.Event, now: dt.datetime):
        if e.all_day:
            days = (e.end.date() - e.start.date()).days
            text = "All day" if days <= 1 else f"All day · day {(self.selected - e.start.date()).days + 1} of {days}"
        elif e.start <= now < e.end:
            text = f"Now · {left_text((e.end - now).total_seconds())} left"
        else:
            text = f"{e.start:%H:%M} – {e.end:%H:%M}"
        row.sub.set_label(text)
        if e.end <= now:
            row.widget.add_css_class("past")
        else:
            row.widget.remove_css_class("past")
        self.join_style(row, e, now)

    def join_style(self, row: Row, e: events.Event, now: dt.datetime):
        """Join is the primary button from SOON_S before until the end; gone once it's over."""
        if not row.join:
            return
        row.join.set_visible(e.end > now)
        soon = (e.start - now).total_seconds() <= SOON_S
        row.join.set_css_classes(["primary" if soon else "pill", "trail"])

    def join(self, link: str):
        launch("xdg-open", link)
        self.hide()

    def timer_row(self, t: dict) -> Row:
        cancel = Gtk.Button(child=label(GLYPH_CLOSE, xalign=0.5), css_classes=["icon"], tooltip_text="Cancel")
        cancel.connect("clicked", lambda _b, tid=t["id"]: self.on_cancel(tid))
        row = Row(timers.title(t), lead=timers.GLYPH_TIMER if t["kind"] == "timer" else timers.GLYPH_REMINDER,
                  lead_cls="badge", sub="", trail=cancel, size="tall")
        row.sub.add_css_class("num")
        return row

    def timer_sub(self, row: Row, t: dict, now: float):
        if self.armed and self.armed[0] == t["id"]:
            row.sub.set_label("Click × again to cancel")
            row.widget.add_css_class("pending")
        else:
            row.sub.set_label(f"{time.strftime('%H:%M', time.localtime(t['due']))} · {countdown(t['due'] - now)} left")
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
        self.show_agenda()


def countdown(secs: float) -> str:
    """Under an hour, to the second (the panel ticks each second): 9:05. Longer: 1 h 30 min."""
    secs = max(0, int(secs + 0.999))
    return f"{secs // 60}:{secs % 60:02d}" if secs < 3600 else left_text(secs)
