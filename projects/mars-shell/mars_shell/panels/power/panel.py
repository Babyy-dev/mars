"""The battery panel: hangs under its bar icon and grows out of it."""

import os
import threading
import time

from gi.repository import GLib, Gdk, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.motion import Presence
from mars_shell.shared.window import GAP, WAYBAR_HEIGHT, layer_window, on_click_outside

from .system import (
    AC_PROFILE, FIRMWARE, GLYPHS, GLYPHS_CHARGING, HISTORY_HOURS, LIMIT_MIN, LIMIT_STEP,
    MODES, PROFILE, RAPL, SAMPLE_EVERY, SAVER_AT, TOGGLES, battery_info, charger, cpu_temp,
    fmt_hours, health_trend, limit_path, load_history, load_state, num, on_ac,
    profile_choices, read, save_state, saved_limit, set_full_once, set_limit, set_profile,
    set_toggle)


WRAP = 34            # chars; wrapped labels would otherwise set the panel width
REFRESH_MS = 2000    # battery numbers / external profile changes
HISTORY_REFRESH = 60  # s between re-reading the history file
NO_ACCESS = "No write access: run setup.sh to install the udev rule."
LIMIT_DEBOUNCE_MS = 300  # don't hammer the EC while the slider is dragged
CHEVRON = "\U000F0140"

CSS = """
.main { padding: 16px; }  /* a shared .glass; text roles, pills, tiles, the slider and
                               switches are shared too (mars_shell/shared/theme.py) */
.batt-glyph { font-size: 34px; min-width: 40px; }

.bar          { color: @fg; min-height: 8px; margin-top: 12px; }
.bar.charging { color: @green; }
.bar.low      { color: @red; }
.chart        { color: @fg; }
.axis label   { font-size: 10px; color: alpha(@fg, 0.4); }

button.expander {
  background: transparent; border: none; box-shadow: none; outline: none;
  padding: 0; margin-top: 8px; min-height: 0;
}
button.expander:hover .meta { color: alpha(@fg, 0.8); }
.chevron      { font-size: 12px; color: alpha(@fg, 0.45); transition: transform 200ms ease; }
.chevron.open { transform: rotate(180deg); }

button.mode        { padding: 10px 0 8px; }  /* a kit .tile */
button.mode .glyph { font-size: 20px; color: inherit; }
button.mode .name  { font-size: 10px; margin-top: 2px; }
"""


def rgba(spec: str) -> Gdk.RGBA:
    color = Gdk.RGBA()
    color.parse(spec)
    return color


class PowerPanel(Panel):
    """The battery panel: hangs under its bar icon and grows out of it (Presence)."""
    name = "power"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.syncing = False   # set while we update widgets from sysfs
        self.limit_timer = 0
        self.history, self.history_at = [], 0.0
        self.energy = None     # (energy_uj, monotonic) for the CPU power reading
        self.green = None
        self.reading = False   # a gather() is out

    def build(self):
        # A transparent full-screen layer: the panel sits in its top-right
        # corner and a click anywhere else closes it, like a popover.
        win = self.win = layer_window(self.host, "power")
        self.root = Gtk.Box()
        win.set_child(self.root)
        on_click_outside(self.root, self.hide)

        self.main = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["glass", "main"],
                            width_request=360)
        self.presence = Presence(self.main, origin=(1.0, 0.0), lift=-8)
        for prop, value in (("hexpand", True), ("halign", Gtk.Align.END), ("valign", Gtk.Align.START),
                            ("margin-top", WAYBAR_HEIGHT + GAP), ("margin-end", GAP)):
            self.presence.set_property(prop, value)
        self.root.append(self.presence)

        self.build_battery()
        if profile_choices():
            self.main.append(Gtk.Box(css_classes=["divider", "section"]))
            self.build_modes()
        if limit_path():
            self.main.append(Gtk.Box(css_classes=["divider", "section"]))
            self.build_limit()
        toggles = [n for n in TOGGLES if (FIRMWARE / n / "current_value").exists()]
        if toggles:
            self.main.append(Gtk.Box(css_classes=["divider", "section"]))
            self.build_toggles(toggles)

        self.error = Gtk.Label(css_classes=["error"], xalign=0, wrap=True, max_width_chars=WRAP,
                               visible=False, margin_top=10)
        self.main.append(self.error)
        if not os.access(PROFILE, os.W_OK):
            self.show_error(NO_ACCESS)

    def on_show(self, args):
        self.green = self.host.theme.color("green")
        self.energy = None  # a fresh CPU power reading, not one spanning the time closed
        self.refresh()
        self.once(700, self.refresh)  # the first CPU power reading
        self.every(REFRESH_MS, self.refresh)

    def on_hide(self):
        self.history, self.history_at = [], 0.0

    # ── sections ──

    def build_battery(self):
        row = Gtk.Box(spacing=12)
        self.batt_glyph = Gtk.Label(css_classes=["batt-glyph"], valign=Gtk.Align.CENTER)
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, valign=Gtk.Align.CENTER, hexpand=True)
        self.batt_pct = Gtk.Label(css_classes=["display", "num"], xalign=0)
        self.batt_detail = Gtk.Label(css_classes=["meta"], xalign=0)
        text.append(self.batt_pct)
        text.append(self.batt_detail)
        row.append(self.batt_glyph)
        row.append(text)
        self.main.append(row)

        self.bar = Gtk.DrawingArea(css_classes=["bar"], content_height=8)
        self.bar.set_draw_func(self.draw_bar)
        self.main.append(self.bar)

        # "Health 82% · 555 cycles  ⌄" doubles as the toggle for the details
        open_ = bool(load_state().get("details_open"))
        line = Gtk.Box()
        self.batt_footer = Gtk.Label(css_classes=["meta"], xalign=0, hexpand=True)
        self.chevron = Gtk.Label(label=CHEVRON, css_classes=["chevron"] + (["open"] if open_ else []))
        line.append(self.batt_footer)
        line.append(self.chevron)
        expander = Gtk.Button(child=line, css_classes=["expander"])
        expander.connect("clicked", self.on_expand)
        self.main.append(expander)

        self.revealer = Gtk.Revealer(transition_type=Gtk.RevealerTransitionType.SLIDE_DOWN,
                                     transition_duration=200, reveal_child=open_)
        details = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, margin_top=12)
        self.chart = Gtk.DrawingArea(css_classes=["chart"], content_height=64)
        self.chart.set_draw_func(self.draw_chart)
        details.append(self.chart)
        self.axis = Gtk.Box(css_classes=["axis"], homogeneous=True, margin_top=4)
        for text, x in ((f"{HISTORY_HOURS}h ago", 0), (f"{HISTORY_HOURS // 2}h", 0.5), ("now", 1)):
            self.axis.append(Gtk.Label(label=text, xalign=x))
        details.append(self.axis)
        self.chart_empty = Gtk.Label(label="Collecting history · the graph fills in over the day",
                                     css_classes=["meta"], xalign=0, wrap=True, max_width_chars=WRAP)
        details.append(self.chart_empty)

        grid = Gtk.Grid(column_spacing=16, row_spacing=4, margin_top=12)
        self.rows = {}
        for i, (key, title) in enumerate((("charger", "Charger"), ("sleep", "Last sleep"),
                                          ("capacity", "Capacity"))):
            k = Gtk.Label(label=title, css_classes=["meta"], xalign=0, valign=Gtk.Align.START)
            v = Gtk.Label(css_classes=["small"], xalign=0, hexpand=True, wrap=True, max_width_chars=26)
            grid.attach(k, 0, i, 1, 1)
            grid.attach(v, 1, i, 1, 1)
            self.rows[key] = (k, v)
        details.append(grid)
        self.revealer.set_child(details)
        self.main.append(self.revealer)

    def build_modes(self):
        head = Gtk.Box(margin_bottom=8)
        head.append(Gtk.Label(label="Power Mode", css_classes=["heading"], xalign=0, hexpand=True))
        self.mode_note = Gtk.Label(css_classes=["meta"])
        head.append(self.mode_note)
        self.main.append(head)
        box = Gtk.Box(spacing=6, homogeneous=True)
        self.mode_buttons = {}
        group = None
        for i, profile in enumerate(profile_choices(), 1):
            label, glyph, _, _ = MODES[profile]
            inner = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
            inner.append(Gtk.Label(label=glyph, css_classes=["glyph"]))
            inner.append(Gtk.Label(label=label, css_classes=["name"]))
            button = Gtk.ToggleButton(child=inner, css_classes=["tile", "mode"], group=group,
                                      tooltip_text=f"{label}  ({i})")
            group = group or button
            button.connect("toggled", self.on_mode, profile)
            self.mode_buttons[profile] = button
            box.append(button)
        self.main.append(box)
        self.cpu_stats = Gtk.Label(css_classes=["meta", "num"], xalign=0, margin_top=8)
        self.main.append(self.cpu_stats)

    def build_limit(self):
        head = Gtk.Box()
        head.append(Gtk.Label(label="Charge Limit", css_classes=["heading"], xalign=0, hexpand=True))
        self.limit_value = Gtk.Label(css_classes=["value", "num"])
        head.append(self.limit_value)
        self.main.append(head)

        self.limit_scale = Gtk.Scale(adjustment=Gtk.Adjustment(lower=LIMIT_MIN, upper=100,
                                                               step_increment=LIMIT_STEP, page_increment=10),
                                     draw_value=False, hexpand=True)
        for mark in range(LIMIT_MIN, 101, 10):
            self.limit_scale.add_mark(mark, Gtk.PositionType.BOTTOM, f"{mark}")
        self.limit_scale.connect("change-value", self.on_limit_drag)
        self.main.append(self.limit_scale)

        row = Gtk.Box(spacing=10, margin_top=6)
        self.limit_hint = Gtk.Label(css_classes=["meta"], xalign=0, hexpand=True, wrap=True, max_width_chars=26,
                                    valign=Gtk.Align.CENTER)
        self.once_button = Gtk.Button(label="100% once", css_classes=["pill"], valign=Gtk.Align.CENTER,
                                      tooltip_text="Charge to full this time; the limit comes back when you unplug")
        self.once_button.connect("clicked", self.on_full_once)
        row.append(self.limit_hint)
        row.append(self.once_button)
        self.main.append(row)

    def build_toggles(self, names):
        self.switches = {}
        for i, name in enumerate(names):
            title, subtitle, glyph = TOGGLES[name]
            row = Gtk.Box(spacing=10, margin_top=10 if i else 0)
            row.append(Gtk.Label(label=glyph, css_classes=["glyph"], valign=Gtk.Align.CENTER))
            text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, hexpand=True, valign=Gtk.Align.CENTER)
            text.append(Gtk.Label(label=title, css_classes=["title"], xalign=0))
            text.append(Gtk.Label(label=subtitle, css_classes=["meta"], xalign=0, wrap=True, max_width_chars=WRAP))
            row.append(text)
            switch = Gtk.Switch(valign=Gtk.Align.CENTER)
            switch.connect("state-set", self.on_toggle, name)
            self.switches[name] = switch
            row.append(switch)
            self.main.append(row)

    # ── state ──

    def refresh(self):
        """Read everything on a worker thread, then show it. The battery is a trip to the
        embedded controller (~110 ms when it has to wake), which mustn't stall mars-shell's
        main loop (the other panels' animations)."""
        if self.reading:
            return
        self.reading = True
        details = self.revealer.get_reveal_child()
        threading.Thread(target=self.gather, args=(details, self.history_at), daemon=True).start()

    def gather(self, details: bool, history_at: float):
        d = {"state": load_state(), "ac": on_ac(), "info": battery_info(), "profile": read(PROFILE),
             "limit": saved_limit(), "temp": cpu_temp(),
             "switches": {n: read(FIRMWARE / n / "current_value") == "1" for n in getattr(self, "switches", {})}}
        try:
            d["energy"] = (int(read(RAPL / "energy_uj")), time.monotonic(), num(RAPL / "max_energy_range_uj"))
        except ValueError:
            d["energy"] = None  # root-only until the udev rule is updated
        if details and d["info"]:
            d["charger"] = charger() if d["ac"] else None
            d["trend"] = health_trend()
            if time.monotonic() - history_at > HISTORY_REFRESH:
                d["history"] = load_history()
        GLib.idle_add(self.show_data, d)

    def show_data(self, d: dict) -> bool:
        self.reading = False
        if not self.built:  # unloaded meanwhile
            return GLib.SOURCE_REMOVE
        self.syncing = True
        state, ac, info = d["state"], d["ac"], d["info"]
        if info:
            level = min(info["capacity"] // 10, 9)
            self.batt_glyph.set_label((GLYPHS_CHARGING if ac else GLYPHS)[level])
            self.batt_pct.set_label(f"{info['capacity']}%")
            self.batt_detail.set_label(info["detail"])
            footer = [f"Health {info['health']}%" if info["health"] else "",
                      f"{info['cycles']} cycles" if info["cycles"] else ""]
            self.batt_footer.set_label(" · ".join(s for s in footer if s) or "Details")
            self.bar.capacity, self.bar.limit = info["capacity"], info["limit"]
            for cls, on in (("charging", info["charging"]),
                            ("low", info["status"] == "Discharging" and info["capacity"] <= SAVER_AT)):
                (self.bar.add_css_class if on else self.bar.remove_css_class)(cls)
            self.bar.queue_draw()
            self.refresh_details(info, state, ac, d)

        if hasattr(self, "mode_buttons"):
            current = d["profile"]
            note = (f"{MODES[AC_PROFILE][0]} while plugged in" if ac
                    else "Battery saver" if state.get("saver") and current == "low-power" else "")
            self.mode_note.set_label(note)
            for profile, button in self.mode_buttons.items():
                button.set_active(profile == current)
            self.cpu_stats.set_label(self.cpu_line(d["energy"], d["temp"]))

        if hasattr(self, "limit_scale") and not self.limit_timer:
            limit, once = d["limit"], bool(state.get("full_once"))
            self.limit_scale.set_value(limit)
            self.show_limit(limit, once)

        for name, switch in getattr(self, "switches", {}).items():
            on = d["switches"].get(name, False)
            switch.set_state(on)
            switch.set_active(on)
        self.syncing = False
        return GLib.SOURCE_REMOVE

    def refresh_details(self, info: dict, state: dict, ac: bool, d: dict):
        if not self.revealer.get_reveal_child() or "trend" not in d:
            return
        if "history" in d:
            self.history, self.history_at = d["history"], time.monotonic()
        has_graph = len(self.history) >= 2
        self.chart.set_visible(has_graph)
        self.axis.set_visible(has_graph)
        self.chart_empty.set_visible(not has_graph)
        self.chart.live = (info["capacity"], ac, info["charging"])
        self.chart.limit = info["limit"]
        self.chart.queue_draw()

        c = d["charger"]
        sleep = state.get("last_sleep")
        sleep_text = ""
        if sleep and sleep.get("hours"):
            ago = time.time() - sleep["t"]
            when = "today" if ago < 86400 else f"{round(ago / 86400)}d ago"
            sleep_text = (f"−{sleep['lost']:g}% over {fmt_hours(sleep['hours'])} · "
                          f"{sleep['lost'] / sleep['hours']:.1f}%/h, {when}")
        capacity = ""
        if info["full"] and info["design"]:
            capacity = f"{info['full'] / 1e6:.2f} of {info['design'] / 1e6:.2f} Ah"
            if trend := d["trend"]:
                capacity += f" · {trend}"
        for key, text in (("charger", c["label"] if c else ""), ("sleep", sleep_text), ("capacity", capacity)):
            k, v = self.rows[key]
            v.set_label(text)
            k.set_visible(bool(text))
            v.set_visible(bool(text))

    def cpu_line(self, reading, temp) -> str:
        parts = []
        if reading is not None:
            energy, now, wrap = reading
            if self.energy and now - self.energy[1] > 0.3:
                delta = energy - self.energy[0]
                if delta < 0:  # counter wrapped
                    delta += wrap
                parts.append(f"{delta / 1e6 / (now - self.energy[1]):.1f} W")
            self.energy = (energy, now)
        if temp is not None:
            parts.append(f"{temp:.0f} °C")
        return f"CPU  {' · '.join(parts)}" if parts else ""

    def show_limit(self, limit: int, once: bool):
        self.limit_value.set_label(f"{limit}%")
        if once:
            self.limit_hint.set_label(f"Filling to 100% · back to {limit}% on unplug")
        elif limit >= 100:
            self.limit_hint.set_label("Charges to full")
        else:
            self.limit_hint.set_label(f"Holds at {limit}% while plugged in")
        self.once_button.set_visible(once or limit < 100)
        (self.once_button.add_css_class if once else self.once_button.remove_css_class)("active")

    def show_error(self, msg: str | None):
        self.error.set_label(msg or "")
        self.error.set_visible(bool(msg))

    def apply(self, fn, *args) -> bool:
        try:
            fn(*args)
        except PermissionError:
            self.show_error(NO_ACCESS)
            return False
        except OSError as e:
            self.show_error(f"Couldn't apply: {e.strerror or e}")
            return False
        self.show_error(None)
        return True

    # ── handlers ──

    def on_expand(self, _button):
        open_ = not self.revealer.get_reveal_child()
        self.revealer.set_reveal_child(open_)
        (self.chevron.add_css_class if open_ else self.chevron.remove_css_class)("open")
        save_state(details_open=open_ or None)
        if open_:
            self.history_at = 0  # reload now
            self.refresh()

    def on_mode(self, button, profile):
        if self.syncing or not button.get_active():
            return
        if not self.apply(set_profile, profile):
            GLib.idle_add(self.refresh)

    def on_limit_drag(self, scale, _scroll, value):
        limit = max(LIMIT_MIN, min(100, round(value / LIMIT_STEP) * LIMIT_STEP))
        scale.set_value(limit)
        self.show_limit(limit, False)
        if self.limit_timer:
            GLib.source_remove(self.limit_timer)
        self.limit_timer = GLib.timeout_add(LIMIT_DEBOUNCE_MS, self.commit_limit, limit)
        return True  # we set the snapped value ourselves

    def commit_limit(self, limit):
        self.limit_timer = 0
        self.apply(set_limit, limit)
        self.refresh()
        return False

    def on_full_once(self, _button):
        self.apply(set_full_once, not load_state().get("full_once"))
        self.refresh()

    def on_toggle(self, switch, on, name):
        if self.syncing:
            return False
        if self.apply(set_toggle, name, on):
            switch.set_state(on)
        return True  # state follows the hardware, not the click

    def on_key(self, name, _state):
        if name and name.isdigit() and hasattr(self, "mode_buttons"):
            buttons = list(self.mode_buttons.values())
            if 1 <= int(name) <= len(buttons):
                buttons[int(name) - 1].set_active(True)
                return True
        return False

    # ── drawing ──

    def draw_bar(self, area, cr, width, height):
        capacity, limit = getattr(area, "capacity", 0), getattr(area, "limit", 100)
        color = area.get_color()
        radius = height / 2

        def pill(x, w):
            if w <= 0:
                return
            w = max(w, height)
            cr.new_sub_path()
            cr.arc(x + w - radius, radius, radius, -1.5708, 1.5708)
            cr.arc(x + radius, radius, radius, 1.5708, 4.7124)
            cr.close_path()
            cr.fill()

        cr.set_source_rgba(color.red, color.green, color.blue, 0.15)
        pill(0, width)
        cr.set_source_rgba(color.red, color.green, color.blue, 1)
        pill(0, width * capacity / 100)
        if limit < 100:  # notch where charging will stop: a cut through the bar
            x = round(width * limit / 100)
            cr.set_operator(0)  # CAIRO_OPERATOR_CLEAR
            cr.rectangle(x - 1.5, 0, 3, height)
            cr.fill()

    def draw_chart(self, area, cr, width, height):
        """Capacity over the last day: a line with a soft fill, green where it
        was charging, broken where there are no samples (asleep / off)."""
        fg, green = area.get_color(), self.green
        now = time.time()
        t0 = now - HISTORY_HOURS * 3600
        capacity, ac, charging = getattr(area, "live", (None, False, False))
        points = [(s["t"], s["c"], s.get("chg", 0)) for s in self.history]
        if capacity is not None:
            points.append((now, capacity, int(charging)))

        def xy(t, c):
            return (t - t0) / (now - t0) * width, height - 1 - (height - 2) * c / 100

        # quiet guides: 50% and the charge limit
        cr.set_line_width(1)
        cr.set_dash([2, 3])
        guides = [(50, 0.10)] + ([(area.limit, 0.25)] if getattr(area, "limit", 100) < 100 else [])
        for level, alpha in guides:
            y = round(xy(now, level)[1]) + 0.5
            cr.set_source_rgba(fg.red, fg.green, fg.blue, alpha)
            cr.move_to(0, y)
            cr.line_to(width, y)
            cr.stroke()
        cr.set_dash([])

        segments, seg = [], []
        for p in points:
            if seg and p[0] - seg[-1][0] > 3 * SAMPLE_EVERY:
                segments.append(seg)
                seg = []
            seg.append(p)
        segments.append(seg)

        cr.set_line_width(1.5)
        cr.set_line_join(1)  # round
        for seg in (s for s in segments if len(s) >= 2):
            coords = [xy(t, c) for t, c, _ in seg]
            cr.move_to(coords[0][0], height)
            for x, y in coords:
                cr.line_to(x, y)
            cr.line_to(coords[-1][0], height)
            cr.close_path()
            cr.set_source_rgba(fg.red, fg.green, fg.blue, 0.08)
            cr.fill()
            for (a, b), (_, _, chg) in zip(zip(coords, coords[1:]), seg[1:]):
                color, alpha = (green, 1) if chg else (fg, 0.9)
                cr.set_source_rgba(color.red, color.green, color.blue, alpha)
                cr.move_to(*a)
                cr.line_to(*b)
                cr.stroke()
