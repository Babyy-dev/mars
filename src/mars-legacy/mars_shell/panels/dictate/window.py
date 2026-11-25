"""The Dictation window: what mars-dictate keeps and how it works, in a normal window
(shared.window.app_window). The launcher opens it ("Dictation"), so does
`mars-shell toggle dictation` and `mars-dictate settings`.

  History   the last 7 days of dictations by day, each with the app it went to: click one
            to copy it, delete one, clear them all
  Words     what it has learned to write your way ("Judie" → "Judy"): add, remove
  Snippets  a phrase said on its own puts in a text: add, remove
  Settings  mars-dictate's switches (mars_dictate/settings.py says what each does)

It's all mars-dictate's files (store.py), read as the window opens and again when one
changes while it's open: a dictation shows up in History as it's typed.
"""

import time

from gi.repository import Gio, GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.apps import by_class, installed
from mars_shell.shared.elastic import elastic
from mars_shell.shared.rows import Group, Row, box, label
from mars_shell.shared.spawn import copy
from mars_shell.shared.tokens import SLIDE_MS
from mars_shell.shared.window import app_window

from . import store

WIDTH, HEIGHT = 600, 720
GLYPH_HISTORY = "\U000F02DA"
GLYPH_DELETE = "\U000F0156"
GLYPH_MIC = "\U000F036C"
TABS = (("history", "History"), ("words", "Words"), ("snippets", "Snippets"), ("settings", "Settings"))
SHOWN_MAX = 400       # history rows built at most (a week of heavy use)
COPIED_MS = 1400      # "Copied" stands in for a row's time this long
CONFIRM_MS = 3000     # Clear History asks again for this long
UNLOAD = ((5, "5 min"), (30, "30 min"), (120, "2 hours"), (0, "Never"))
LOWER = (("speakers", "On speakers"), ("always", "Always"), ("never", "Never"))

SWITCHES = (
    ("While You Talk", (
        ("live", "Type as you talk", "Words go into the field while you speak"),
        ("hands_free", "Double-tap for hands-free", "Keeps listening until you press the key again"),
        ("pill", "Show the pill", "Off: a plain line of text instead"),
    )),
    ("Cleanup and Learning", (
        ("cleanup", "Clean up corrections and lists", "“No, six” fixes what came before; a 2.3 GB model, loaded only when needed"),
        ("learn", "Learn from your fixes", "A misheard word you fix right after dictating is written your way from then on"),
    )),
)

CSS = """
.page { padding: 4px 20px 24px; }
.topbar { padding: 18px 20px 12px; }
.tabs { margin-left: 12px; }
.tabs button.pill { margin-left: 6px; }
.adder { padding: 8px 10px; }
.adder entry.field { min-height: 30px; }
.arrow { margin: 0 8px; }
.row .sub.copied { color: @accent; }
.note { margin: 0 0 12px; }
"""


def day_name(t: float) -> str:
    today = time.localtime()
    then = time.localtime(t)
    days = (time.mktime(today[:3] + (0, 0, 0, 0, 0, -1)) - time.mktime(then[:3] + (0, 0, 0, 0, 0, -1))) / 86400
    if round(days) == 0:
        return "Today"
    if round(days) == 1:
        return "Yesterday"
    return time.strftime("%A %-d %B", then)


class DictationWindow(Panel):
    name = "dictation"
    css = CSS
    unload_after = 120

    def __init__(self, host):
        super().__init__(host)
        self.monitor = None
        self.pending = None   # a refresh waiting for writes to settle
        self.apps = None      # window class -> its app (shared.apps), while open
        self.loading = False  # setting switches from the file: not a change of the user's
        self.confirming = None

    # ── building ──

    def build(self):
        win = self.win = app_window(self.host, "dictation", "Dictation", WIDTH, HEIGHT)
        win.connect("close-request", lambda _w: self.hide() or True)
        outer = box(True)
        top = box(False, "topbar")
        top.append(label("Dictation", "headline", hexpand=True))
        tabs = box(False, "tabs", valign=Gtk.Align.CENTER)
        self.tab_buttons = {}
        for key, title in TABS:
            button = Gtk.Button(label=title, css_classes=["pill"])
            button.connect("clicked", lambda _b, k=key: self.go(k))
            tabs.append(button)
            self.tab_buttons[key] = button
        top.append(tabs)
        outer.append(top)
        self.stack = Gtk.Stack(transition_type=Gtk.StackTransitionType.CROSSFADE,
                               transition_duration=SLIDE_MS, vexpand=True)
        outer.append(self.stack)
        win.set_child(outer)
        self.pages = {key: self.page(key) for key, _ in TABS}
        self.build_history()
        self.build_words()
        self.build_snippets()
        self.build_settings()
        self.go("history")

    def page(self, key: str) -> Gtk.Box:
        content = box(True, "page")
        scroller = Gtk.ScrolledWindow(child=content, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
        self.stack.add_named(elastic(scroller), key)
        return content

    def go(self, key: str) -> None:
        self.stack.set_visible_child_name(key)
        for k, button in self.tab_buttons.items():
            (button.add_css_class if k == key else button.remove_css_class)("active")

    # ── open and closed ──

    def show(self, args=()) -> None:
        """`open dictation [history|words|snippets|settings]`: that tab, open or not."""
        super().show(args)
        if args and args[0] in self.pages:
            self.go(args[0])

    def on_show(self, args):
        self.refresh()
        directory = Gio.File.new_for_path(str(store.DATA))
        try:
            self.monitor = directory.monitor_directory(Gio.FileMonitorFlags.NONE, None)
            self.monitor.connect("changed", self.on_file)
        except GLib.Error:
            self.monitor = None

    def on_hide(self):
        if self.monitor:
            self.monitor.cancel()
            self.monitor = None
        if self.pending:
            GLib.source_remove(self.pending)
            self.pending = None
        self.history_box_clear()  # the rows go; the next open builds them fresh
        self.word_group.clear()
        self.snippet_group.clear()
        self.apps = None  # (apps installed meanwhile)

    def on_file(self, _monitor, file, _other, _event) -> None:
        name = file.get_basename()
        if name.endswith((".tmp", ".lock")):
            return
        if self.pending:
            GLib.source_remove(self.pending)
        self.pending = GLib.timeout_add(120, self.settled)

    def settled(self) -> bool:
        self.pending = None
        if self.shown:
            self.refresh()
        return GLib.SOURCE_REMOVE

    def refresh(self) -> None:
        self.fill_history()
        self.fill_words()
        self.fill_snippets()
        self.fill_settings()

    # ── History ──

    def build_history(self):
        page = self.pages["history"]
        self.history_off = box(False, "note")
        self.history_off.append(label("History is off: nothing new is kept.", "meta", hexpand=True,
                                      valign=Gtk.Align.CENTER))
        turn_on = Gtk.Button(label="Turn On", css_classes=["plain", "filled"])
        turn_on.connect("clicked", lambda _b: store.set_setting("history", True))
        self.history_off.append(turn_on)
        page.append(self.history_off)
        self.history_box = box(True)
        page.append(self.history_box)
        self.history_empty = box(True)
        self.history_empty.append(label(GLYPH_HISTORY, "glyph", "vacant", xalign=0.5, margin_top=48, margin_bottom=6))
        self.history_empty.append(label("Nothing dictated in the last 7 days", "meta", xalign=0.5))
        page.append(self.history_empty)
        self.history_foot = box(False, margin_top=10)
        self.history_foot.append(label("Kept 7 days, on this laptop only.", "footer", hexpand=True,
                                       valign=Gtk.Align.CENTER))
        self.clear_button = Gtk.Button(label="Clear History", css_classes=["plain", "filled"])
        self.clear_button.connect("clicked", lambda _b: self.clear_history())
        self.history_foot.append(self.clear_button)
        page.append(self.history_foot)

    def history_box_clear(self) -> None:
        while child := self.history_box.get_first_child():
            self.history_box.remove(child)

    def fill_history(self) -> None:
        entries = store.history()[:SHOWN_MAX]
        self.history_off.set_visible(not store.settings()["history"])
        self.history_box_clear()
        self.history_empty.set_visible(not entries)
        self.history_foot.set_visible(bool(entries))
        day, group = None, None
        for entry in entries:
            name = day_name(entry["t"])
            if name != day:
                day = name
                self.history_box.append(label(name, "header", *(() if group else ("first",))))
                group = Group(self.history_box)
            group.add(self.history_row(entry).widget, indent=True)

    def history_row(self, entry: dict) -> Row:
        app = self.app(entry["app"])
        when = time.strftime("%H:%M", time.localtime(entry["t"]))
        sub = f"{when} · {app[0]}" if app else when
        delete = Gtk.Button(css_classes=["icon"], tooltip_text="Delete")
        delete.set_child(label(GLYPH_DELETE, xalign=0.5))
        row = Row(entry["text"], sub=sub, size="tall", trail=delete,
                  **({"icon": app[1]} if app and app[1] else {"lead": GLYPH_MIC}),
                  on_click=lambda: self.copied(row, entry["text"], sub))
        row.title.set_wrap(True)
        row.title.set_lines(2)
        row.title.set_margin_top(6)
        row.sub.set_margin_bottom(6)
        row.widget.set_tooltip_text("Click to copy")
        delete.connect("clicked", lambda _b: store.forget_dictation(entry["t"]))
        return row

    def copied(self, row: Row, text: str, sub: str) -> None:
        copy(text)
        row.sub.set_label("Copied")
        row.sub.add_css_class("copied")

        def back():
            row.sub.set_label(sub)
            row.sub.remove_css_class("copied")
        self.once(COPIED_MS, back)

    def app(self, cls: str):
        """(name, icon) of the app a dictation went to, from its window class; just the
        class, no icon, without a desktop entry for it."""
        if not cls:
            return None
        if self.apps is None:
            self.apps = by_class(installed())
        app = self.apps.get(cls.lower())
        return (app.get_name(), app.get_icon()) if app else (cls, None)

    def clear_history(self) -> None:
        if not self.confirming:
            self.clear_button.set_label("Clear All?")
            self.confirming = True

            def calm():
                self.confirming = None
                self.clear_button.set_label("Clear History")
            self.once(CONFIRM_MS, calm)
            return
        self.confirming = None
        self.clear_button.set_label("Clear History")
        store.clear_history()

    # ── Words and Snippets ──

    def adder(self, page: Gtk.Box, first: str, second: str, on_add) -> tuple[Gtk.Entry, Gtk.Entry]:
        """A row of two fields and Add: on_add(a, b) once both have something."""
        group = Group(page)
        row = box(False, "adder")
        a = Gtk.Entry(css_classes=["field"], placeholder_text=first, hexpand=True)
        b = Gtk.Entry(css_classes=["field"], placeholder_text=second, hexpand=True)
        add = Gtk.Button(label="Add", css_classes=["primary"], margin_start=8, sensitive=False)
        row.append(a)
        row.append(label("→", "meta", "arrow", valign=Gtk.Align.CENTER))
        row.append(b)
        row.append(add)
        group.add(row)

        def ready(*_):
            add.set_sensitive(bool(a.get_text().strip() and b.get_text().strip()))

        def go(*_):
            if not add.get_sensitive():
                (b if a.get_text().strip() else a).grab_focus()
                return
            on_add(a.get_text().strip(), b.get_text().strip())
            a.set_text("")
            b.set_text("")
            a.grab_focus()

        a.connect("changed", ready)
        b.connect("changed", ready)
        a.connect("activate", lambda _e: b.grab_focus())
        b.connect("activate", go)
        add.connect("clicked", go)
        return a, b

    def removable(self, title: str, sub: str, forget) -> Row:
        delete = Gtk.Button(css_classes=["icon"], tooltip_text="Remove")
        delete.set_child(label(GLYPH_DELETE, xalign=0.5))
        delete.connect("clicked", lambda _b: forget())
        return Row(title, sub=sub, size="tall", trail=delete)

    def build_words(self):
        page = self.pages["words"]
        page.append(label("Add a Word", "header", "first"))
        self.adder(page, "Heard as (Judie)", "Written as (Judy)", store.add_word)
        page.append(label("Names and words it gets wrong for you. Fix one right after a dictation and "
                          "it's learned; or select your fix and press Ctrl+Alt+Copilot.", "footer", wrap=True))
        page.append(label("Your Words", "header"))
        self.word_group = Group(page)
        self.words_empty = label("None yet", "footer")
        page.append(self.words_empty)

    def fill_words(self) -> None:
        self.word_group.clear()
        entries = store.words()
        self.word_group.box.set_visible(bool(entries))
        self.words_empty.set_visible(not entries)
        for heard, meant in entries:
            self.word_group.add(self.removable(meant, f"heard as “{heard}”",
                                               lambda h=heard: store.forget_word(h)).widget)

    def build_snippets(self):
        page = self.pages["snippets"]
        page.append(label("Add a Snippet", "header", "first"))
        self.adder(page, "Say (my email)", "Puts in (\\n for a new line)", store.add_snippet)
        page.append(label("Say the phrase on its own, as a whole sentence, and the text goes in "
                          "instead. In a longer sentence it's just words.", "footer", wrap=True))
        page.append(label("Your Snippets", "header"))
        self.snippet_group = Group(page)
        self.snippets_empty = label("None yet", "footer")
        page.append(self.snippets_empty)

    def fill_snippets(self) -> None:
        self.snippet_group.clear()
        entries = store.snippets()
        self.snippet_group.box.set_visible(bool(entries))
        self.snippets_empty.set_visible(not entries)
        for phrase, text in entries:
            self.snippet_group.add(self.removable(f"“{phrase}”", text.replace("\n", " ↵ "),
                                                  lambda p=phrase: store.forget_snippet(p)).widget)

    # ── Settings ──

    def build_settings(self):
        page = self.pages["settings"]
        self.switches = {}
        self.choices = {}  # setting -> {value: its pill}
        for i, (title, rows) in enumerate(SWITCHES):
            page.append(label(title, "header", *(() if i else ("first",))))
            group = Group(page)
            for key, name, sub in rows:
                group.add(self.switch_row(key, name, sub).widget)
            if i == 0:
                group.add(self.choice_row("lower", "Lower other sound", LOWER,
                                          "So the mic doesn't hear it; headphones don't need it").widget)
        page.append(label("Privacy and Memory", "header"))
        group = Group(page)
        group.add(self.switch_row("history", "Keep history", "7 days, on this laptop only").widget)
        group.add(self.choice_row("unload_after", "Free memory when unused", UNLOAD,
                                  "Speech to text takes ~1 GB; it's back in ~3 s").widget)
        page.append(label("Changes count from your next dictation.", "footer"))

    def choice_row(self, key: str, name: str, options, sub: str) -> Row:
        """A setting with a few values, as a row of pills; the current one is active."""
        choices = box(False, spacing=4)
        self.choices[key] = {}
        for value, text in options:
            button = Gtk.Button(label=text, css_classes=["pill"])
            button.connect("clicked", lambda _b, v=value: store.set_setting(key, v))
            choices.append(button)
            self.choices[key][value] = button
        row = Row(name, sub=sub, size="tall", trail=choices)
        row.sub.set_wrap(True)
        return row

    def switch_row(self, key: str, name: str, sub: str) -> Row:
        switch = Gtk.Switch(valign=Gtk.Align.CENTER)
        switch.connect("notify::active", lambda s, _p: self.loading or store.set_setting(key, s.get_active()))
        self.switches[key] = switch
        row = Row(name, sub=sub, size="tall", trail=switch)
        row.sub.set_wrap(True)
        return row

    def fill_settings(self) -> None:
        values = store.settings()
        self.loading = True
        try:
            for key, switch in self.switches.items():
                switch.set_active(values[key])
        finally:
            self.loading = False
        for key, buttons in self.choices.items():
            for value, button in buttons.items():
                (button.add_css_class if value == values[key] else button.remove_css_class)("active")
