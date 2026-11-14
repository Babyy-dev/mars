"""The launcher's window: a search field and, under it, what matches, best first. The
card grows and shrinks with the results (shared Grow), so the list never jumps.

Every source answers as you type (apps.py, calc.py, extras.py); the ones that need the
network or a slow program (lookup.py, qalc) answer a moment after typing stops, on a
thread, and their rows join the list when they come."""

import threading

from gi.repository import Gdk, GLib, Graphene, Gsk, Gtk, Pango

from mars_shell.panel import Panel
from mars_shell.shared import hypr
from mars_shell.shared.motion import Grow, Presence
from mars_shell.shared.tokens import BODY, DISPLAY, FONT_TEXT, PILL, SHADOW_ROOM
from mars_shell.shared.window import click_off, layer_window, on_click_outside

from . import calc, extras, lookup, shortcuts, things, timers
from .apps import Apps
from .projects import Projects
from .settings import Settings

WIDTH = 800 + 2 * SHADOW_ROOM[0]  # an 800 px card (anyrun's) and its shadow's room
SHOWN = 8           # rows at most
SLOW_AFTER_MS = 250  # typing stopped this long: ask the slow sources
ICON = 28           # px, a row's icon
TOP = 0.2           # the card's top, as a fraction of the screen's height (anyrun's)
PROSE_LINES = 3     # a definition's lines before it's cut short
RUNNING_GAP = 2     # px between a running app's icon and its dot
PICKS = 9           # Alt+1..9 opens the row with that number

CSS = f"""
.main  {{ margin: {SHADOW_ROOM[1]}px {SHADOW_ROOM[0]}px {SHADOW_ROOM[2]}px; }}
.lead-slot .glyph {{ min-width: 0; }}
.lead-slot .glyph.symbol {{ font-family: {FONT_TEXT}; font-size: {DISPLAY}px; color: @fg; }}  /* the row is the symbol */
.swatch {{ min-width: 20px; min-height: 20px; border-radius: {PILL}px; }}
.running {{ min-width: 4px; min-height: 4px; border-radius: {PILL}px; background-color: @accent; }}  /* an app that's open: on */
.results .divider {{ margin-top: 0; }}
.prose {{ font-size: {BODY}px; }}
"""


class LauncherPanel(Panel):
    name = "launcher"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.apps = Apps()
        self.projects = Projects()
        self.settings = Settings(host)
        self.things = []      # the settings and devices, as they are this time it opened
        self.shortcuts = []   # the key bindings, read when it opens
        self.results = []
        self.slow_results = []
        self.text = ""
        self.gen = 0          # bumped on every keystroke: a slow answer to an old query is dropped
        self.numbers_shown = False  # Alt is held: rows show Alt+1..9
        self.slow_timer = 0
        self.slow_lock = threading.Lock()
        self.slow_next = None   # (gen, text) for the slow worker, the newest only
        self.slow_busy = False  # the one worker thread is running

    # ── building ──

    def build(self):
        # the whole screen, transparent but for the card: the card grows and shrinks inside
        # it (a layer that resized every frame would cost more, and GTK won't shrink one),
        # and a click anywhere else closes it
        win = self.win = layer_window(self.host, "launcher")
        root = Gtk.Box()
        win.set_child(root)
        # (as a popover's: a click on a bar icon also opens that icon's panel)
        on_click_outside(root, lambda x, y, button: click_off(self, x, y, button), where=True)
        main = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["glass", "padded", "main"])
        main.set_size_request(WIDTH, -1)
        self.presence = Presence(main, origin=(0.5, 0.0))
        self.presence.set_hexpand(True)
        self.presence.set_halign(Gtk.Align.CENTER)
        self.presence.set_valign(Gtk.Align.START)
        root.append(self.presence)

        # search_delay 0: GTK otherwise holds each keystroke back 150 ms (the search itself
        # takes 1-10 ms)
        self.search = Gtk.SearchEntry(css_classes=["search-hero"], hexpand=True, search_delay=0,
                                      placeholder_text="Search apps, windows, or the web")
        self.search.connect("search-changed", self.on_search)
        self.search.connect("activate", lambda *_: self.activate(alt=False))
        main.append(self.search)

        self.body = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["results"], visible=False)
        self.body.append(Gtk.Box(css_classes=["divider"]))
        self.listbox = Gtk.ListBox(selection_mode=Gtk.SelectionMode.BROWSE, css_classes=["rows"])
        self.listbox.connect("row-activated", lambda _lb, row: self.activate(alt=False, row=row))
        self.body.append(self.listbox)
        self.grow = Grow(self.body)
        main.append(self.grow)
        keys = Gtk.EventControllerKey()
        keys.connect("modifiers", self.on_modifiers)
        win.add_controller(keys)

    def on_preload(self):
        self.apps.refresh()
        self.projects.refresh([])  # each project's workspace.json read now, not on first open
        self.projects.drop()
        # timers set before a reboot: systemd forgot them, timers.json didn't
        threading.Thread(target=timers.rearm, name="timer-rearm", daemon=True).start()

    # ── opening and closing ──

    def on_show(self, args):
        monitors = hypr.query("monitors") or []
        focused = next((m for m in monitors if m.get("focused")), None)
        height = int(focused["height"] / focused["scale"]) if focused else 1080
        self.presence.set_margin_top(int(height * TOP) + 50 - SHADOW_ROOM[1])  # where anyrun's card was
        self.apps.refresh()
        self.projects.refresh([w for w, *_ in self.apps.windows])
        self.things = self.settings.things() + timers.things()
        self.shortcuts = shortcuts.load()
        self.search.set_text("")
        self.update()
        self.grow.settle()
        self.win.set_focus(self.search)

    def on_hide(self):
        self.gen += 1
        self.cancel_slow()
        self.search.set_text("")
        self.listbox.remove_all()
        self.results = self.slow_results = []
        self.things = self.shortcuts = []
        self.projects.drop()

    # ── searching ──

    def on_search(self, entry):
        self.text = entry.get_text()
        self.gen += 1
        self.slow_results = []
        self.update()
        self.cancel_slow()
        if self.text.strip() and (lookup.prefixed(self.text) or calc.CONVERT.search(self.text)):
            self.slow_timer = GLib.timeout_add(SLOW_AFTER_MS, self.ask_slow, self.gen, self.text)

    def update(self, keep_selection: bool = False) -> None:
        text = self.text
        words = text.lower().split()
        if lookup.prefixed(text):
            found = []  # its answer comes from the slow side
        elif extras.prefixed(text):
            found = extras.results(text, words, 0)
        else:
            found = calc.results(text) + self.apps.results(words)
            # a project row stands in for its window's row
            found = [r for r in found if r.key not in self.projects.claimed]
            found += self.projects.results(words)
            converting = bool(calc.CONVERT.search(text))
            if not converting:  # ("100 c to f": its letters aren't Connect VPN to France)
                found += things.match(self.things, things.parse(words))
            found += timers.results(text, converting=converting)
            found += shortcuts.match(self.shortcuts, words)
            found += extras.results(text, words, len(found) + len(self.slow_results))
        found += self.slow_results
        found.sort(key=lambda r: -r.score)
        self.show_results(found[:SHOWN], keep_selection)

    def cancel_slow(self) -> None:
        if self.slow_timer:
            GLib.source_remove(self.slow_timer)
            self.slow_timer = 0

    def ask_slow(self, gen: int, text: str) -> bool:
        self.slow_timer = 0
        with self.slow_lock:
            self.slow_next = (gen, text)
            if self.slow_busy:
                return GLib.SOURCE_REMOVE  # the worker picks it up when its request is done
            self.slow_busy = True
        threading.Thread(target=self.slow_work, name="launcher-lookup", daemon=True).start()
        return GLib.SOURCE_REMOVE

    def slow_work(self) -> None:
        """One request at a time, the newest query first: every pause while typing a
        sentence would otherwise start its own thread and request (and get the translator
        rate-limiting us), for answers got_slow throws away."""
        while True:
            with self.slow_lock:
                job, self.slow_next = self.slow_next, None
                if job is None:
                    self.slow_busy = False
                    return
            gen, text = job
            if gen != self.gen:
                continue
            found = lookup.slow(text) if lookup.prefixed(text) else calc.slow(text)
            GLib.idle_add(self.got_slow, gen, found)

    def got_slow(self, gen: int, found) -> bool:
        if gen == self.gen and self.shown and found:
            self.slow_results = found
            self.update(keep_selection=not lookup.prefixed(self.text))
        return GLib.SOURCE_REMOVE

    # ── rows ──

    def show_results(self, results, keep_selection: bool) -> None:
        selected = self.listbox.get_selected_row()
        keep = selected.result.key if keep_selection and selected else None
        self.results = results
        self.listbox.remove_all()
        self.numbers_shown = False
        first = chosen = None
        for result in results:
            row = self.make_row(result)
            self.listbox.append(row)
            first = first or row
            if keep and result.key == keep:
                chosen = row
        self.body.set_visible(bool(results))
        if chosen or first:
            self.listbox.select_row(chosen or first)

    def make_row(self, result) -> Gtk.ListBoxRow:
        row = Gtk.ListBoxRow()
        row.result = result
        box = Gtk.Box(spacing=12)
        box.append(self.lead(result))
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, hexpand=True, valign=Gtk.Align.CENTER)
        # max_width_chars=1: a label asks only for a sliver and fills what the card gives it
        # (asked for its whole text, a long one widened the card past the screen's middle)
        if result.prose:  # a sentence: wrapped, up to PROSE_LINES, in the body's weight
            title = Gtk.Label(label=result.title, css_classes=["prose"], xalign=0, wrap=True,
                              wrap_mode=Pango.WrapMode.WORD_CHAR, lines=PROSE_LINES,
                              ellipsize=Pango.EllipsizeMode.END, max_width_chars=1)
        else:
            title = Gtk.Label(label=result.title, css_classes=["title"], xalign=0, max_width_chars=1,
                              ellipsize=Pango.EllipsizeMode.END, single_line_mode=True)
        text.append(title)
        row.title_label = title
        if result.sub:
            text.append(Gtk.Label(label=result.sub, css_classes=["meta"], xalign=0, max_width_chars=1,
                                  ellipsize=Pango.EllipsizeMode.END, single_line_mode=True))
        box.append(text)
        row.kind = result.kind + (f"   ⇧↵ {result.alt_hint}" if result.alt and result.alt_hint else "")
        row.caption = Gtk.Label(label=row.kind, css_classes=["caption", "num"], valign=Gtk.Align.CENTER)
        box.append(row.caption)
        row.set_child(box)
        return row

    @staticmethod
    def lead(result) -> Gtk.Widget:
        slot = Gtk.Box(css_classes=["lead-slot"], valign=Gtk.Align.CENTER, hexpand=False)
        slot.set_size_request(ICON, ICON)  # (hexpand=False: a centred child mustn't widen it)
        if result.gicon is not None and result.running:  # a dot under the icon, as in a dock
            slot.append(RunningIcon(result.gicon))
        elif result.gicon is not None:
            slot.append(Gtk.Image(gicon=result.gicon, pixel_size=ICON))
        elif result.swatch:
            rgba = Gdk.RGBA()
            rgba.parse(result.swatch)
            dot = Gtk.DrawingArea(css_classes=["swatch"], halign=Gtk.Align.CENTER,
                                  valign=Gtk.Align.CENTER, hexpand=True, vexpand=True)
            dot.set_draw_func(draw_swatch, rgba)
            slot.append(dot)
        else:
            classes = ["glyph", "symbol"] if result.kind == "Symbol" else ["glyph"]
            slot.append(IconSized(Gtk.Label(label=result.glyph, css_classes=classes)))
        return slot

    # ── keys ──

    def on_key(self, name, state):
        ctrl = state & Gdk.ModifierType.CONTROL_MASK
        alt = state & Gdk.ModifierType.ALT_MASK
        if alt and name in [str(n) for n in range(1, PICKS + 1)]:
            rows = list(self.rows())
            if int(name) <= len(rows):
                self.activate(alt=False, row=rows[int(name) - 1])
        elif name in ("Down", "Tab") or (ctrl and name in ("j", "n")):
            self.move(+1)
        elif name in ("Up", "ISO_Left_Tab") or (ctrl and name in ("k", "p")):
            self.move(-1)
        elif name in ("Return", "KP_Enter"):
            self.activate(alt=bool(state & Gdk.ModifierType.SHIFT_MASK))
        else:
            return False
        return True

    def on_modifiers(self, _keys, state) -> bool:
        """Alt held: each row's number (Alt+1..9) in place of what it is."""
        held = bool(state & Gdk.ModifierType.ALT_MASK)
        if held != self.numbers_shown:
            self.numbers_shown = held
            for i, row in enumerate(self.rows()):
                row.caption.set_label(f"Alt+{i + 1}" if held and i < PICKS else row.kind)
        return False

    def move(self, step: int) -> None:
        rows = list(self.rows())
        if not rows:
            return
        current = self.listbox.get_selected_row()
        i = rows.index(current) if current in rows else -1
        self.listbox.select_row(rows[max(0, min(len(rows) - 1, i + step))])

    def rows(self):
        child = self.listbox.get_first_child()
        while child:
            if isinstance(child, Gtk.ListBoxRow):
                yield child
            child = child.get_next_sibling()

    def activate(self, alt: bool, row=None) -> None:
        row = row or self.listbox.get_selected_row()
        if row is None:
            return
        result = row.result
        if result.key == "note":
            return
        if result.confirm and not getattr(row, "armed", False):  # (Restart: Enter twice)
            row.armed = True
            row.title_label.set_label(result.confirm)
            return
        (result.alt if alt and result.alt else result.run)()
        self.hide()


class RunningIcon(Gtk.Widget):
    """An open app's icon, its dot under it in the row's padding: the slot stays the icon's
    size, so a running app's row is as tall as the others (room for the dot made it 6 px
    taller, and the list's rhythm uneven)."""

    __gtype_name__ = "MarsLauncherRunningIcon"

    def __init__(self, gicon):
        super().__init__()
        self.icon = Gtk.Image(gicon=gicon, pixel_size=ICON)
        self.icon.set_parent(self)
        self.dot = Gtk.Box(css_classes=["running"])
        self.dot.set_parent(self)

    def do_measure(self, orientation, for_size):
        return ICON, ICON, -1, -1

    def do_size_allocate(self, width, height, baseline):
        self.icon.allocate(width, height, -1, None)
        w = self.dot.measure(Gtk.Orientation.HORIZONTAL, -1)[1]
        h = self.dot.measure(Gtk.Orientation.VERTICAL, -1)[1]
        at = Gsk.Transform().translate(Graphene.Point().init((width - w) / 2, height + RUNNING_GAP))
        self.dot.allocate(w, h, -1, at)

    def do_dispose(self):
        for child in (self.icon, self.dot):
            if child.get_parent() is self:  # (dispose can come twice)
                child.unparent()


class IconSized(Gtk.Widget):
    """Its child centred in an icon's square, whatever size the child is: a wide symbol (∅,
    ⟹) spills into the gap beside it instead of pushing its row's title right of the
    others."""

    __gtype_name__ = "MarsLauncherIconSized"

    def __init__(self, child: Gtk.Widget):
        super().__init__(hexpand=True)
        self.child = child
        child.set_parent(self)

    def do_measure(self, orientation, for_size):
        return ICON, ICON, -1, -1

    def do_size_allocate(self, width, height, baseline):
        w = max(width, self.child.measure(Gtk.Orientation.HORIZONTAL, -1)[1])
        h = max(height, self.child.measure(Gtk.Orientation.VERTICAL, w)[1])
        at = Gsk.Transform().translate(Graphene.Point().init((width - w) / 2, (height - h) / 2))
        self.child.allocate(w, h, -1, at)

    def do_dispose(self):
        if self.child.get_parent() is self:  # (dispose can come twice)
            self.child.unparent()


def draw_swatch(_area, cr, w, h, rgba):
    cr.arc(w / 2, h / 2, min(w, h) / 2, 0, 6.2832)
    cr.set_source_rgba(rgba.red, rgba.green, rgba.blue, 1)
    cr.fill_preserve()
    cr.set_source_rgba(1, 1, 1, 0.35)
    cr.set_line_width(1)
    cr.stroke()
