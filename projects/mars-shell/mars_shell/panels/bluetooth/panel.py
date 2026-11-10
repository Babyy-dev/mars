"""The Bluetooth panel: hangs under the bar's Bluetooth icon and grows out of it. Its main
page is here; the details page is pages.py, what clicks and the agent do is actions.py."""

import time
from types import SimpleNamespace

from gi.repository import GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.elastic import elastic
from mars_shell.shared.motion import Presence
from mars_shell.shared.rows import END, Group, Row, box, label
from mars_shell.shared.spinner import Spinner
from mars_shell.shared.window import GAP, WAYBAR_HEIGHT, layer_window, on_click_outside

from .actions import Actions
from .bluez import ADAPTER, BATTERY, DEVICE, Bluez, error_name, error_text, log, prop
from .look import CSS, GLYPH_BACK, GLYPH_CONNECTED, GLYPH_INFO, GLYPH_OFF, GLYPH_ON, LIST_MAX, WIDTH, battery, \
    glyph
from .pages import Pages

UNAVAILABLE = {"nobluez": "The Bluetooth service (bluetoothd) isn't running.",
               "noadapter": "This computer has no Bluetooth adapter, or it's switched off in the firmware."}


class BluetoothPanel(Pages, Actions, Panel):
    """Pages builds and draws the details page, Actions does what clicks and the agent's
    calls ask; this is the rest: building, opening, reading BlueZ, the main page."""
    name = "bluetooth"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.bluez = None
        self.syncing = False
        self.busy = {}           # device path -> "connecting" | "disconnecting" | "pairing"
        self.errors = {}         # device path -> (message, until)
        self.error = None        # (message, until): the panel's own line
        self.armed = None        # the device Forget was clicked once for
        self.detail = None       # device path the details page shows
        self.pairing = None      # device path our Pair is out for (one at a time)
        self.called_off = False  # ...and it was canceled here
        self.prompt = None       # what the agent asks or shows (actions.py)
        self.discovery = None    # adapter path we asked to discover on, while open
        self.order = []          # other devices' paths, nearest first when the set last changed
        self.listed = None

    # ── building ──

    def build(self):
        win = self.win = layer_window(self.host, "bluetooth")
        root = Gtk.Box()
        win.set_child(root)
        on_click_outside(root, self.hide)

        self.main = box(True, "glass", "main", width_request=WIDTH)
        self.presence = Presence(self.main, origin=(1.0, 0.0), lift=-8)
        for name, value in (("hexpand", True), ("halign", Gtk.Align.END), ("valign", Gtk.Align.START),
                            ("margin-top", WAYBAR_HEIGHT + GAP), ("margin-end", GAP)):
            self.presence.set_property(name, value)
        root.append(self.presence)

        self.stack = Gtk.Stack(hhomogeneous=True, vhomogeneous=False, interpolate_size=True,
                               transition_duration=200)
        self.main.append(self.stack)
        self.build_main()
        self.build_details()
        self.build_ask()
        self.bluez = Bluez(self.refresh)

    def page(self, name: str, title: str | None = None) -> Gtk.Box:
        page = box(True, valign=Gtk.Align.START)
        if title is not None:
            bar = Gtk.CenterBox(css_classes=["navbar"])
            back = Gtk.Button(css_classes=["back"], valign=Gtk.Align.CENTER)
            inner = box(False, spacing=2)
            inner.append(label(GLYPH_BACK, "glyph", valign=Gtk.Align.CENTER))
            inner.append(label("Bluetooth", valign=Gtk.Align.CENTER))
            back.set_child(inner)
            back.connect("clicked", lambda _b: self.back())
            bar.set_start_widget(back)
            page.title = label(title, "navtitle", ellipsize=END, max_width_chars=20)
            bar.set_center_widget(page.title)
            page.append(bar)
        self.stack.add_named(page, name)
        return page

    def build_main(self):
        page = self.page("main")
        g = Group(page)
        self.power = Gtk.Switch()
        self.power.connect("state-set", self.on_power)
        self.hero = Row("Bluetooth", lead=GLYPH_OFF, lead_cls="badge", sub="", trail=self.power, size="tall",
                        title_cls=("strong",))
        g.add(self.hero.widget)

        self.lists = box(True)
        self.scroll = Gtk.ScrolledWindow(child=self.lists, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                         propagate_natural_height=True, max_content_height=LIST_MAX)
        page.append(elastic(self.scroll))
        self.mine_head = label("My Devices", "header")
        self.lists.append(self.mine_head)
        self.mine = box(True)
        self.lists.append(self.mine)

        head = box(False, "headerbox")
        head.append(label("Other Devices", "header", hexpand=True))
        self.spinner = Spinner(valign=Gtk.Align.CENTER)
        head.append(self.spinner)
        self.lists.append(head)
        self.others = box(True)
        self.lists.append(self.others)

        # what's wrong when there's no Bluetooth to show
        self.empty = box(True, "unavailable", visible=False)
        self.empty.append(label("Bluetooth is unavailable", "empty", xalign=0.5, wrap=True))
        self.empty_why = label("", "footer", xalign=0.5, justify=Gtk.Justification.CENTER, wrap=True,
                               max_width_chars=40)
        self.empty.append(self.empty_why)
        page.append(self.empty)

        self.status = label("", "footer", "error", wrap=True, max_width_chars=40, visible=False)
        page.append(self.status)

    # ── open and close ──

    def on_show(self, args):
        self.stack.set_transition_type(Gtk.StackTransitionType.NONE)
        self.stack.set_visible_child_name("main")
        self.armed = None
        self.listed = None
        self.order = []
        self.refresh()  # (starts discovery once BlueZ is read: on the first open the manager may still be coming)
        self.every(1000, self.expire)

    def on_hide(self):
        if self.prompt:  # nobody left to answer it (a pairing that needs no code goes on)
            self.cancel_pairing()
        self.stop_discovery()
        self.listed = None
        self.unplace_ask()
        self.clear(self.mine)
        self.clear(self.others)

    def on_key(self, name, _state):
        if name != "Escape":
            return False
        if self.prompt or self.pairing:
            self.cancel_pairing()
        elif self.stack.get_visible_child_name() != "main":
            self.back()
        else:
            return False
        return True

    def go(self, name: str):
        self.armed = None
        self.stack.set_transition_type(Gtk.StackTransitionType.SLIDE_LEFT if name != "main"
                                       else Gtk.StackTransitionType.SLIDE_RIGHT)
        self.stack.set_visible_child_name(name)
        self.listed = None
        self.refresh()

    def back(self):
        self.go("main")

    # ── reading BlueZ ──

    def read(self) -> SimpleNamespace:
        bluez = self.bluez
        s = SimpleNamespace(state="nobluez", adapter=None, discovering=False, devices=[])
        if bluez is None or bluez.loading():
            s.state = "loading"
            return s
        if not bluez.running():
            return s
        adapters = bluez.objects(ADAPTER)
        if not adapters:
            s.state = "noadapter"
            return s
        # the powered one, if there are several (a dongle beside the built-in one)
        s.adapter, a = next(((p, a) for p, a in adapters if prop(a, "Powered")), adapters[0])
        power = prop(a, "PowerState", "on" if prop(a, "Powered") else "off")
        s.state = {"on": "on", "off-blocked": "blocked", "off-enabling": "turning-on",
                   "on-disabling": "turning-off"}.get(power, "off")
        s.discovering = prop(a, "Discovering", False)
        for path, d in bluez.objects(DEVICE):
            if prop(d, "Adapter") != s.adapter:
                continue
            s.devices.append(SimpleNamespace(
                path=path, name=prop(d, "Alias") or prop(d, "Name") or prop(d, "Address", "?"),
                named=prop(d, "Name") is not None, address=prop(d, "Address", ""), icon=prop(d, "Icon"),
                paired=prop(d, "Paired", False) or prop(d, "Bonded", False), trusted=prop(d, "Trusted", False),
                connected=prop(d, "Connected", False), blocked=prop(d, "Blocked", False),
                rssi=prop(d, "RSSI"), battery=prop(bluez.get(path, BATTERY), "Percentage")))
        return s

    def start_discovery(self, adapter: str):
        """Look for devices while the panel is open (BlueZ ends it if we go away)."""
        self.discovery = adapter

        def started(_r, err):
            if err and error_name(err) != "InProgress":
                log(f"discovery: {error_text(err)}")
        # no repeat signals for adverts that haven't changed: a quieter bus while it runs
        self.bluez.call(adapter, ADAPTER, "SetDiscoveryFilter",
                        GLib.Variant("(a{sv})", ({"DuplicateData": GLib.Variant("b", False)},)),
                        lambda _r, _e: self.bluez.call(adapter, ADAPTER, "StartDiscovery", None, started))

    def stop_discovery(self):
        if self.discovery and self.bluez:
            self.bluez.call(self.discovery, ADAPTER, "StopDiscovery", None, lambda _r, _e: None)
        self.discovery = None

    def expire(self):
        now = time.monotonic()
        stale = [p for p, (_m, until) in self.errors.items() if until < now]
        for p in stale:
            del self.errors[p]
        if self.error and self.error[1] < now:
            self.error = None
            stale.append(None)
        if stale:
            self.listed = None
            self.refresh()

    # ── drawing ──

    def refresh(self):
        if not self.built or not self.shown:
            return
        self.syncing = True
        try:
            s = self.read()
            if s.state == "on" and self.discovery != s.adapter:
                self.start_discovery(s.adapter)
            elif s.state != "on":
                self.discovery = None  # BlueZ stops it with the power
            self.draw_main(s)
            if self.stack.get_visible_child_name() == "details":
                self.draw_details(s)
        finally:
            self.syncing = False

    def draw_main(self, s):
        on = s.state == "on"
        unavailable = s.state in UNAVAILABLE
        connected = [d for d in s.devices if d.connected]
        badge = self.hero.lead
        badge.set_label(GLYPH_CONNECTED if on and connected else GLYPH_ON if on else GLYPH_OFF)
        (badge.add_css_class if on else badge.remove_css_class)("on")
        self.hero.sub.set_label({"loading": "", "on": "On", "blocked": "Off · Airplane mode",
                                 "turning-on": "Turning on…", "turning-off": "Turning off…"}.get(
                                     s.state, "Unavailable" if unavailable else "Off"))
        self.power.set_state(on or s.state in ("loading", "turning-on"))
        self.power.set_active(on or s.state in ("loading", "turning-on"))
        self.power.set_sensitive(s.state not in ("loading", "turning-on", "turning-off") and not unavailable)

        self.empty.set_visible(unavailable)
        if unavailable:
            self.empty_why.set_label(UNAVAILABLE[s.state])
        self.scroll.set_visible(on)
        self.spinner.set_visible(s.discovering)
        self.spinner.set_spinning(s.discovering)
        if on:
            self.draw_lists(s)

        error = self.error if self.error and self.error[1] > time.monotonic() else None
        self.status.set_visible(bool(error))
        if error:
            self.status.set_label(error[0])

    def draw_lists(self, s):
        mine = sorted((d for d in s.devices if d.paired),
                      key=lambda d: (not d.connected, d.name.casefold()))
        found = {d.path: d for d in s.devices if not d.paired and d.named and not d.blocked}
        if set(found) != set(self.order):  # re-sort only when the set changes: rows don't hop about
            level = lambda p: found[p].rssi if found[p].rssi is not None else -999  # noqa: E731
            self.order = sorted(found, key=level, reverse=True)
        others = [found[p] for p in self.order]
        prompt = self.prompt
        key = ([(d.path, d.name, d.icon, d.connected, d.battery) for d in mine],
               [(d.path, d.name, d.icon) for d in others], tuple(self.busy.items()),
               tuple((p, m) for p, (m, _u) in self.errors.items()),
               prompt and (prompt.path, prompt.kind, prompt.code, prompt.entered), s.discovering)
        if prompt and prompt.kind in ("pin", "passkey") and self.listed is not None:
            return  # keep the rows still while a code is typed (focus stays put)
        if key == self.listed:
            return
        self.listed = key
        self.unplace_ask()
        self.clear(self.mine)
        self.clear(self.others)

        self.mine_head.set_visible(bool(mine))
        if mine:
            g = Group(self.mine)
            for d in mine:
                g.add(self.device_row(d).widget, indent=True)
        if others:
            g = Group(self.others)
            for d in others:
                g.add(self.device_row(d).widget, indent=True)
                if prompt and prompt.path == d.path:
                    g.box.append(self.ask)
                    self.show_prompt(d)
        else:
            self.others.append(label("Looking for devices…" if s.discovering else "No devices found",
                                     "footer", margin_bottom=4))

    def device_row(self, d) -> Row:
        busy = self.busy.get(d.path)
        sub = None
        if busy:
            sub = {"connecting": "Connecting…", "disconnecting": "Disconnecting…", "pairing": "Pairing…"}[busy]
            if self.prompt and self.prompt.path == d.path:
                sub = None  # the code under it says it
        elif d.path in self.errors:
            sub = self.errors[d.path][0]
        elif d.connected:
            sub = "Connected"
        spinner = None
        if busy and sub:
            spinner = Spinner(spinning=True, valign=Gtk.Align.CENTER)
        info = None
        if d.paired:
            info = Gtk.Button(child=label(GLYPH_INFO, xalign=0.5), css_classes=["icon"], tooltip_text="Details")
            info.connect("clicked", lambda _b, p=d.path: self.open_details(p))
        value = battery(d.battery) if d.connected and d.battery is not None else None
        row = Row(d.name, lead=glyph(d.icon), lead_cls="badge", sub=sub, value=value, value_cls=("num",),
                  extra=spinner, trail=info, size="tall",
                  on_click=lambda p=d.path: self.activate(p))
        if d.connected:
            row.lead.add_css_class("on")
        if sub and d.path in self.errors and not busy:
            row.sub.add_css_class("error")
        if busy:
            row.widget.add_css_class("pending")
        if value:
            row.value.set_tooltip_text(f"Battery {d.battery}%")
        return row

    @staticmethod
    def clear(parent: Gtk.Box):
        while child := parent.get_first_child():
            parent.remove(child)
