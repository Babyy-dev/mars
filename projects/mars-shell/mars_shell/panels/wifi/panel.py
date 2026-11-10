"""The Wi-Fi panel: hangs under the bar's Wi-Fi icon and grows out of it. Its main page
is here; the other pages are pages.py, what clicks do is actions.py."""

import threading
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
from .hotspot_page import HotspotPage
from .iwd import (ADAPTER, DEVICE, DIAG, KNOWN, NETWORK, OFFLINE, STATION, Iwd, addresses, band, bars,
                  captive, prop, quality, rate, security)
from .look import CSS, GLYPH_BACK, GLYPH_CHECK, GLYPH_LOCK, GLYPH_OFF, GLYPH_REFRESH, HIDDEN_NOTE, LINK_MS, \
    LIST_MAX, SIGNAL, WIDTH
from .pages import Pages


class WifiPanel(Pages, HotspotPage, Actions, Panel):
    """Pages builds and draws the sub-pages (HotspotPage the hotspot's), Actions does
    what clicks and iwd's agent calls ask; this is the rest: building, opening, reading
    iwd, the main page."""
    name = "wifi"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.iwd = None
        self.syncing = False
        self.signals = {}        # network path -> dBm, from the last ordered scan results
        self.was_scanning = False
        self.diag = None         # StationDiagnostic of the joined network
        self.info = {}           # addresses() of the joined network
        self.info_for = None
        self.portal = None       # captive() for portal_for
        self.portal_for = None
        self.joining = None      # network path our Connect is out for
        self.hidden = None       # (name, password) while joining a hidden network
        self.gave = None         # network path we answered a password for (to retry a wrong one)
        self.asking = None       # (network path, invocation): iwd waits for a password
        self.ask_note = None
        self.errors = {}         # network path -> (message, until)
        self.error = None        # (message, until): the panel's own line
        self.armed = None        # "forget" after one click on Forget
        self.detail = None       # known-network (or network) path the details page shows
        self.detail_from = "main"
        self.listed = None
        self.saved_listed = None
        self.wps = False
        self.primed = False      # scanned and asked for levels since this open (iwd may come up late)
        self.want_details = False
        self.current_path = self.current_known = None
        self.init_hotspot()

    # ── building ──

    def build(self):
        win = self.win = layer_window(self.host, "wifi")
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
        self.build_other()
        self.build_saved()
        self.build_hotspot()
        self.iwd = Iwd(self.refresh, self.on_agent)

    def page(self, name: str, title: str | None = None) -> Gtk.Box:
        page = box(True, valign=Gtk.Align.START)
        if title is not None:
            bar = Gtk.CenterBox(css_classes=["navbar"])
            back = Gtk.Button(css_classes=["back"], valign=Gtk.Align.CENTER)
            inner = box(False, spacing=2)
            inner.append(label(GLYPH_BACK, "glyph", valign=Gtk.Align.CENTER))
            back.label = label("Wi-Fi", valign=Gtk.Align.CENTER)
            inner.append(back.label)
            back.set_child(inner)
            back.connect("clicked", lambda _b: self.back())
            bar.set_start_widget(back)
            page.title = label(title, "navtitle", ellipsize=END, max_width_chars=20)
            bar.set_center_widget(page.title)
            page.back = back
            page.append(bar)
        self.stack.add_named(page, name)
        return page

    def build_main(self):
        page = self.page("main")
        g = Group(page)
        self.power = Gtk.Switch()
        self.power.connect("state-set", self.on_power)
        self.hero = Row("Wi-Fi", lead=GLYPH_OFF, lead_cls="badge", sub="", trail=self.power, size="tall",
                        title_cls=("strong",))
        g.add(self.hero.widget)

        self.current_group = Group(page)
        self.current_group.box.set_margin_top(10)
        self.current = Row("", lead=SIGNAL[0], sub="", check=True, chevron=True,
                           on_click=lambda: self.open_details(self.current_known or self.current_path))
        self.current.check.set_label(GLYPH_CHECK)
        self.current.sub.add_css_class("num")
        self.current_group.add(self.current.widget)
        self.sign_in = Row("Sign In to Network…", title_cls=("accent",), on_click=self.on_sign_in)
        self.current_group.add(self.sign_in.widget)
        self.sign_in_sep = self.sign_in.widget.get_prev_sibling()

        head = box(False, "headerbox")
        self.list_title = label("Networks", "header", hexpand=True)
        head.append(self.list_title)
        self.spinner = Spinner(valign=Gtk.Align.CENTER)
        head.append(self.spinner)
        self.rescan = Gtk.Button(child=label(GLYPH_REFRESH, xalign=0.5), css_classes=["icon"],
                                 tooltip_text="Scan again", valign=Gtk.Align.CENTER)
        self.rescan.connect("clicked", lambda _b: self.scan())
        head.append(self.rescan)
        self.list_head = head
        page.append(head)

        self.list = box(True)
        self.scroll = Gtk.ScrolledWindow(child=self.list, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                         propagate_natural_height=True, max_content_height=LIST_MAX)
        page.append(elastic(self.scroll))

        # the password field a join asks for: one, moved under whichever row asks
        self.ask = box(True, "ask")
        line = box(False, spacing=8)
        self.ask_entry = Gtk.PasswordEntry(show_peek_icon=True, hexpand=True, placeholder_text="Password",
                                           css_classes=["field"])
        self.ask_entry.connect("activate", lambda _e: self.answer())
        self.ask_entry.connect("changed", lambda _e: self.ask_join.set_sensitive(bool(self.ask_entry.get_text())))
        line.append(self.ask_entry)
        self.ask_join = Gtk.Button(child=label("Join"), css_classes=["primary"], sensitive=False)
        self.ask_join.connect("clicked", lambda _b: self.answer())
        line.append(self.ask_join)
        self.ask.append(line)
        self.ask_msg = label("", "sub", margin_top=6, wrap=True, max_width_chars=34, visible=False)
        self.ask.append(self.ask_msg)

        self.more = box(True, margin_top=14)
        page.append(self.more)
        g = Group(self.more)
        self.hotspot_row = Row("Personal Hotspot", value="Off", value_cls=("num",), chevron=True,
                               on_click=lambda: self.go("hotspot"))
        g.add(self.hotspot_row.widget)
        g.add(Row("Other Network…", chevron=True, on_click=lambda: self.go("other")).widget)
        self.saved_row = Row("Saved Networks", value="", value_cls=("num",), chevron=True,
                             on_click=lambda: self.go("saved"))
        g.add(self.saved_row.widget)

        self.status = label("", "footer", "error", wrap=True, max_width_chars=40, visible=False)
        page.append(self.status)

    # ── open and close ──

    def on_show(self, args):
        self.stack.set_transition_type(Gtk.StackTransitionType.NONE)
        page = args[0] if args and args[0] in ("other", "saved", "details", "hotspot") else "main"
        self.want_details = page == "details"  # the joined network's, once iwd has been read
        self.stack.set_visible_child_name("main" if self.want_details else page)
        self.armed = None
        self.listed = self.saved_listed = None
        self.portal_for = self.info_for = None
        self.primed = False
        self.refresh()  # (scans once iwd is there: on the first open the manager may still be coming)
        self.every(LINK_MS, self.link)
        self.every(1000, self.expire)
        self.poll_hotspot()
        self.every(LINK_MS, self.poll_hotspot)

    def on_hide(self):
        self.cancel_ask()
        self.hidden_name.set_text("")
        self.hidden_pass.set_text("")
        self.hidden_msg.set_label(HIDDEN_NOTE)
        self.hidden_msg.remove_css_class("error")
        self.diag = None
        self.on_hide_hotspot()

    def on_key(self, name, _state):
        if name != "Escape":
            return False
        if self.asking:
            self.cancel_ask()
            self.refresh()
        elif self.hs_edit.get_visible():
            self.close_edit()
        elif self.stack.get_visible_child_name() != "main":
            self.back()
        else:
            return False
        return True

    def go(self, name: str):
        forward = name != "main" and not (name == "saved" and self.stack.get_visible_child_name() == "details")
        self.armed = None
        self.stack.set_transition_type(Gtk.StackTransitionType.SLIDE_LEFT if forward
                                       else Gtk.StackTransitionType.SLIDE_RIGHT)
        self.stack.set_visible_child_name(name)
        self.saved_listed = None
        if name == "other":
            self.hidden_name.grab_focus()
        self.refresh()

    def back(self):
        page = self.stack.get_visible_child_name()
        self.go(self.detail_from if page == "details" else "main")

    # ── reading iwd ──

    def read(self) -> SimpleNamespace:
        iwd = self.iwd
        s = SimpleNamespace(state="noiwd", device=None, ifname="wlan0", powered=False, adapter=None,
                            adapter_on=True, mode=None, scanning=False, connected=None,
                            networks=[], known=[])
        if not iwd or iwd.manager is None:
            s.state = "loading"
            return s
        if not iwd.running():
            return s
        devices = iwd.objects(DEVICE)
        if not devices:
            s.state = "nodevice"
            return s
        s.device, dev = devices[0]
        s.ifname = prop(dev, "Name", "wlan0")
        s.powered = prop(dev, "Powered", False)
        s.mode = prop(dev, "Mode")
        s.adapter = prop(dev, "Adapter")
        s.adapter_on = prop(iwd.get(s.adapter, ADAPTER), "Powered", True)
        st = iwd.get(s.device, STATION)
        s.state = "off" if not (s.powered and s.adapter_on) else prop(st, "State", s.mode or "off")
        s.scanning = prop(st, "Scanning", False)
        s.connected = prop(st, "ConnectedNetwork")
        for path, n in iwd.objects(NETWORK):
            if prop(n, "Device") != s.device:
                continue
            s.networks.append(SimpleNamespace(
                path=path, name=prop(n, "Name", ""), kind=prop(n, "Type", ""), known=prop(n, "KnownNetwork"),
                connected=prop(n, "Connected", False), dbm=self.signals.get(path)))
        for path, k in iwd.objects(KNOWN):
            s.known.append(SimpleNamespace(
                path=path, name=prop(k, "Name", ""), kind=prop(k, "Type", ""), hidden=prop(k, "Hidden", False),
                auto=prop(k, "AutoConnect", True), last=prop(k, "LastConnectedTime")))
        return s

    def ordered(self):
        """Signal levels for the networks, from iwd's last scan."""
        s = self.read()
        if s.device and s.state not in OFFLINE:
            self.iwd.call(s.device, STATION, "GetOrderedNetworks", None, self.got_ordered)

    def got_ordered(self, result, err):
        if err is None and result:
            self.signals = {path: level / 100 for path, level in result[0]}
            self.listed = None
            self.refresh()

    def scan(self):
        s = self.read()
        if s.device and s.state not in OFFLINE:
            self.iwd.call(s.device, STATION, "Scan", None, lambda _r, _e: None)

    def link(self):
        """The joined network's live numbers, and (once per join) its addresses and whether
        a sign-in page is in the way."""
        if not self.shown:
            return
        s = self.read()
        if s.state not in ("connected", "roaming"):
            self.diag = None
            return
        self.iwd.call(s.device, DIAG, "GetDiagnostics", None, self.got_diag)
        if self.info_for != s.connected:
            self.info_for = s.connected
            ifname, net = s.ifname, s.connected
            threading.Thread(target=lambda: GLib.idle_add(self.got_info, net, addresses(ifname)),
                             daemon=True).start()
        if self.portal_for != s.connected:
            self.portal_for, self.portal = s.connected, None
            net = s.connected
            threading.Thread(target=lambda: GLib.idle_add(self.got_portal, net, captive()), daemon=True).start()

    def got_diag(self, result, err):
        self.diag = result[0] if err is None and result else None
        self.refresh()

    def got_info(self, net, info):
        if net == self.info_for:
            self.info = info
            self.refresh()
        return GLib.SOURCE_REMOVE

    def got_portal(self, net, portal):
        if net == self.portal_for:
            self.portal = portal
            self.refresh()
        return GLib.SOURCE_REMOVE

    def expire(self):
        now = time.monotonic()
        stale = [p for p, (_m, until) in self.errors.items() if until < now]
        for p in stale:
            del self.errors[p]
        if stale or (self.error and self.error[1] < now):
            if self.error and self.error[1] < now:
                self.error = None
            self.listed = None
            self.refresh()

    # ── drawing ──

    def refresh(self):
        if not self.built or not self.shown:
            return
        self.syncing = True
        try:
            s = self.read()
            if self.want_details and s.state != "loading":
                self.want_details = False
                net = self.iwd.get(s.connected, NETWORK)
                if net:
                    self.detail, self.detail_from = prop(net, "KnownNetwork") or s.connected, "main"
                    self.stack.set_visible_child_name("details")
            if not self.primed and s.state not in OFFLINE:
                self.primed = True
                self.ordered()
                self.scan()
                GLib.idle_add(lambda: self.link() and False)
            if self.was_scanning and not s.scanning:
                self.ordered()  # a scan just finished: new levels
            self.was_scanning = s.scanning
            self.draw_main(s)
            page = self.stack.get_visible_child_name()
            if page == "details":
                self.draw_details(s)
            elif page == "saved":
                self.draw_saved(s)
            elif page == "other":
                self.draw_other(s)
            elif page == "hotspot":
                self.draw_hotspot()
        finally:
            self.syncing = False

    def draw_main(self, s):
        on = s.state not in OFFLINE
        net = next((n for n in s.networks if n.path == s.connected), None)
        self.current_path = s.connected
        self.current_known = net.known if net else None
        joined = s.state in ("connected", "roaming") and net is not None

        badge = self.hero.lead
        if joined:
            dbm = self.diag.get("RSSI") if self.diag else net.dbm
            badge.set_label(SIGNAL[bars(dbm)])
        else:
            badge.set_label(SIGNAL[4] if on else GLYPH_OFF)
        (badge.add_css_class if on else badge.remove_css_class)("on")
        sub = {"loading": "", "noiwd": "iwd isn't running", "nodevice": "No Wi-Fi adapter", "off": "Off",
               "connecting": f"Joining {net.name}…" if net else "Joining…",
               "disconnecting": "Disconnecting…", "disconnected": "Not connected",
               "ap": "Hotspot"}.get(s.state, net.name if net else "Not connected")
        if joined:
            sub = "Connected"
        self.hero.sub.set_label(sub)
        self.power.set_state(on or s.state == "loading")
        self.power.set_active(on or s.state == "loading")
        self.power.set_sensitive(s.state not in ("loading", "noiwd", "nodevice"))

        self.current_group.box.set_visible(joined)
        if joined:
            self.current.title.set_label(net.name)
            dbm = self.diag.get("RSSI") if self.diag else net.dbm
            self.current.lead.set_label(SIGNAL[bars(dbm)])
            parts = []
            if self.diag:
                parts.append(band(self.diag.get("Frequency", 0)))
                parts.append(rate(self.diag.get("RxBitrate")))
            if self.portal:
                parts = ["Sign-in required"]
            self.current.sub.set_label(" · ".join(parts) or "Connected")
            self.current.sub.set_visible(True)
        self.sign_in.widget.set_visible(bool(joined and self.portal))
        if self.sign_in_sep:
            self.sign_in_sep.set_visible(bool(joined and self.portal))

        lists = on and s.state != "ap"
        self.list_head.set_visible(lists)
        self.scroll.set_visible(lists)
        self.more.set_visible(s.state not in ("loading", "noiwd", "nodevice"))
        self.spinner.set_visible(s.scanning)
        self.spinner.set_spinning(s.scanning)
        self.rescan.set_visible(not s.scanning)
        self.saved_row.value.set_label(str(len(s.known)) if s.known else "None")
        self.hotspot_row.value.set_label(self.hotspot_summary())
        if lists:
            self.draw_list(s)

        error = self.error if self.error and self.error[1] > time.monotonic() else None
        self.status.set_visible(bool(error))
        if error:
            self.status.set_label(error[0])

    def draw_list(self, s):
        others = [n for n in s.networks if n.path != s.connected or s.state not in ("connected", "roaming")]
        level = lambda n: n.dbm if n.dbm is not None else -200  # noqa: E731
        known = sorted((n for n in others if n.known), key=level, reverse=True)
        fresh = sorted((n for n in others if not n.known), key=level, reverse=True)
        asking = self.asking[0] if self.asking else None
        key = ([(n.path, n.name, n.kind, bars(n.dbm)) for n in known],
               [(n.path, n.name, n.kind, bars(n.dbm)) for n in fresh],
               self.joining, asking, s.state, tuple(self.errors.items()))
        if self.asking and self.listed is not None:
            return  # keep the rows still while a password is typed (focus stays put)
        if key == self.listed:
            return
        self.listed = key
        if self.ask.get_parent():
            self.ask.get_parent().remove(self.ask)
        while child := self.list.get_first_child():
            self.list.remove(child)

        # the header above the list names the first group; a second gets its own
        both = bool(known and fresh)
        self.list_title.set_label("Known Networks" if both else "Networks")
        first = True
        for nets in (known, fresh):
            if not nets:
                continue
            if not first:
                self.list.append(label("Other Networks", "header"))
            first = False
            g = Group(self.list)
            for n in nets:
                g.add(self.network_row(n, s).widget)
                if n.path == asking:
                    g.box.append(self.ask)
        if first:
            self.list.append(label("Looking for networks…" if s.scanning else "No networks found",
                                   "footer", margin_bottom=4))

    def network_row(self, n, s) -> Row:
        sub = None
        if n.path == self.joining or (s.state == "connecting" and n.path == s.connected):
            sub = "Asking for the password" if self.asking and self.asking[0] == n.path else "Joining…"
        elif n.path in self.errors:
            sub = self.errors[n.path][0]
        elif n.kind == "8021x" and not n.known:
            sub = "Enterprise · needs setup"
        lock = label(GLYPH_LOCK, "lock", "mono", valign=Gtk.Align.CENTER) if n.kind != "open" else None
        row = Row(n.name, lead=SIGNAL[bars(n.dbm)], sub=sub, extra=lock,
                  on_click=lambda p=n.path: self.join(p))
        if n.path in self.errors and row.sub:
            row.sub.add_css_class("error")
        if n.path == self.joining:
            row.widget.add_css_class("pending")
        row.widget.set_tooltip_text(f"{quality(n.dbm)} signal ({n.dbm:.0f} dBm) · {security(n.kind)}"
                                    if n.dbm is not None else security(n.kind))
        return row
