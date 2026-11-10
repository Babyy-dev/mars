"""The VPN panel: hangs under the bar's shield, grouped rows at desktop density.

Every row is a shared Row, so they all sit on one grid:
  | 10 pad | 28 lead (icon/flag/badge) | 10 gap | text ... | value | check | 24 | 10 pad |
with the trailing columns (check, disclosure) present on every row of a list whether
filled or not. Pages share one height (the main page's), so moving between them, or the
VPN changing state, never moves or resizes anything.

Anything that opens a window of its own (the file picker, the password prompt, a browser)
waits until the panel is out of the way: an overlay would cover it.
"""

import os
import subprocess
import threading
import time

from gi.repository import Gio, GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.elastic import elastic
from mars_shell.shared.motion import Presence
from mars_shell.shared.rows import Group, Row, box, label
from mars_shell.shared.window import GAP, WAYBAR_HEIGHT, layer_window, on_click_outside

from .files import import_files, remove_profiles
from .lists import GLYPH_EARTH, GLYPH_HOME, NAV, Lists
from .network import EXIT_FRESH, current_wifi, remember_exit
from .places import (GET, fetch_places, flag, key_title, place, profile, profiles, resolve,
                     target)
from .state import HELPER, MULLVAD_NAME, NO_HELPER, PLACES, load_state, notify, read_json, save_state
from .tunnel import connect_to, disconnect, set_killswitch, status
from .waybar import GLYPH_OFF, GLYPH_WAIT, GLYPHS

WIDTH = 340
REFRESH_MS = 1000
ERROR_FOR = 8        # s an error stays in the status line
PAGES = ("main", "places", "servers", "on-demand")
GLYPH_BACK, GLYPH_OUT = "\U000F0141", "\U000F03CC"

CSS = """
.main { padding: 10px; }  /* the card is the shared .glass; rows, switches, fields too */
.lead.flag { font-size: 18px; color: @fg; transform: translateX(0.5px); }  /* a flag's ink: on the badge's centre */
.footer + .header { margin-top: 10px; }      /* the footer's line box already adds air */

/* the disclosure column: a chevron button, or an empty box holding its width */
.spacer, button.icon.disclose { min-width: 24px; margin-right: -6px; }
button.icon.open label { transform: rotate(90deg); }
button.icon.minus { margin-right: -6px; }  /* centred on the chevrons' line, like .disclose */
button.icon.minus label { font-size: 16px; color: @red; }
button.plain.remove { margin-right: -8px; padding: 2px 8px; }

/* the search field's icon on the lead column, its text where row titles start (81), and
   its clear button on the chevrons' line */
entry.search-field { padding-left: 15px; padding-right: 7px; }
entry.search-field > image:first-child { margin-right: 10px; transform: translateX(0.5px); }  /* + GTK's own 6 */

/* sub-page lists: the scrollbar rides in the card's padding, not on the groups' edge */
scrolledwindow.gutter { margin-right: -10px; }
.gutter-in { margin-right: 10px; }
scrolledwindow undershoot.top { background: linear-gradient(to bottom, alpha(@bg, 0.85), alpha(@bg, 0) 12px); }
scrolledwindow undershoot.bottom { background: linear-gradient(to top, alpha(@bg, 0.85), alpha(@bg, 0) 12px); }
"""


def fmt_clock(t: float) -> str:
    s = int(time.time() - t)
    return f"{s // 3600}:{s // 60 % 60:02d}:{s % 60:02d}" if s >= 3600 else f"{s // 60}:{s % 60:02d}"


def spawn(*args: str) -> None:
    subprocess.Popen(list(args), start_new_session=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def in_background(work, done) -> None:
    """work() on a thread, then done(its result) back on the main loop."""
    threading.Thread(target=lambda: GLib.idle_add(lambda r: done(r) and False, work()), daemon=True).start()


class VpnPanel(Lists, Panel):
    name = "vpn"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.syncing = False
        self.busy = None         # place being connected to, "" while disconnecting, None when idle
        self.error = None        # (message, until)
        self.exit = None         # exit_info() for now, False if the lookup failed, None while asking
        self.exit_for = ()
        self.open = set()        # countries whose cities are showing
        self.marks = {}          # place key -> Row
        self.here = None         # the place the Server row shows (checked in the list)
        self.listed = self.servers_listed = self.trusted_listed = None
        self.armed = None        # what a remove button was clicked once for
        self.ssid = None

    # ── window and pages ──

    def build(self):
        win = self.win = layer_window(self.host, "vpn")
        root = Gtk.Box()
        win.set_child(root)
        on_click_outside(root, self.hide)
        card = box(True, "glass", "main", width_request=WIDTH)
        self.presence = Presence(card, origin=(1.0, 0.0), lift=-8)
        for prop, value in (("hexpand", True), ("halign", Gtk.Align.END), ("valign", Gtk.Align.START),
                            ("margin-top", WAYBAR_HEIGHT + GAP), ("margin-end", GAP)):
            self.presence.set_property(prop, value)
        root.append(self.presence)
        self.stack = Gtk.Stack(hhomogeneous=True, vhomogeneous=True, transition_duration=200)
        card.append(self.stack)

        main = self.build_main()
        # every other page gets exactly the main page's height (their lists scroll inside it)
        height = main.measure(Gtk.Orientation.VERTICAL, WIDTH - 20)[1]
        self.build_places(height)
        self.build_servers(height)
        self.build_on_demand(height)

    def on_show(self, args):
        """args: a page to open on (`mars-shell open vpn servers`), else the main one."""
        self.stack.set_transition_type(Gtk.StackTransitionType.NONE)
        self.stack.set_visible_child_name(args[0] if args and args[0] in PAGES else "main")
        self.search.set_text("")
        self.open.clear()
        self.armed = None
        self.listed = self.servers_listed = self.trusted_listed = None
        self.exit, self.exit_for = None, ()  # where the internet sees you: ask again
        if not os.path.exists(HELPER):
            self.error = (NO_HELPER, time.monotonic() + 3600)
        self.refresh()
        self.every(REFRESH_MS, self.refresh)
        in_background(current_wifi, self.got_wifi)
        if not read_json(PLACES, {}) and any(MULLVAD_NAME.fullmatch(p["name"]) for p in profiles()):
            in_background(fetch_places, lambda _: self.refresh())

    def on_hide(self):
        # the places list is the one big thing (a row per country); built again when needed
        while child := self.places.get_first_child():
            self.places.remove(child)
        self.marks, self.listed = {}, None

    def on_key(self, name, _state):
        if name != "Escape":
            return False
        if self.stack.get_visible_child_name() == "places" and self.search.get_text():
            self.search.set_text("")
        elif self.stack.get_visible_child_name() != "main":
            self.go("main")
        else:
            return False
        return True

    def page(self, name: str, title: str | None = None) -> Gtk.Box:
        page = box(True, valign=Gtk.Align.START)
        if title is not None:
            bar = Gtk.CenterBox(css_classes=["navbar"])
            back = Gtk.Button(css_classes=["back"], valign=Gtk.Align.CENTER)
            inner = box(False, spacing=2)
            inner.append(label(GLYPH_BACK, "glyph", valign=Gtk.Align.CENTER))
            inner.append(label("VPN", valign=Gtk.Align.CENTER))
            back.set_child(inner)
            back.connect("clicked", lambda _b: self.go("main"))
            bar.set_start_widget(back)
            bar.set_center_widget(label(title, "navtitle"))
            page.append(bar)
        self.stack.add_named(page, name)
        return page

    def body(self, page: Gtk.Box, height: int, used: int) -> Gtk.Box:
        """What's below a sub-page's navigation bar: scrolls within the shared height."""
        content = box(True, "gutter-in")
        fits = max(80, height - used)
        page.append(elastic(Gtk.ScrolledWindow(child=content, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                               css_classes=["gutter"], min_content_height=fits,
                                               max_content_height=fits)))
        return content

    def go(self, name: str):
        self.armed = None
        self.stack.set_transition_type(Gtk.StackTransitionType.SLIDE_RIGHT if name == "main"
                                       else Gtk.StackTransitionType.SLIDE_LEFT)
        self.stack.set_visible_child_name(name)
        self.servers_listed = self.trusted_listed = None
        self.refresh()

    def build_main(self) -> Gtk.Box:
        page = self.page("main")
        g = Group(page)
        self.power = Gtk.Switch()
        self.power.connect("state-set", self.on_power)
        self.hero = Row("VPN", lead=GLYPH_OFF, lead_cls="badge", sub="", trail=self.power, size="tall",
                        title_cls=("strong",))
        self.hero.sub.add_css_class("num")  # the connected clock
        g.add(self.hero.widget)
        self.location = Row("Location", value="")
        g.add(self.location.widget)
        self.address = Row("IP Address", value="", value_cls=("num",))
        g.add(self.address.widget)

        page.append(label("Server", "header"))
        g = Group(page)
        self.server = Row("", lead=GLYPH_EARTH, lead_cls="flag", value="", chevron=True,
                          on_click=lambda: self.go("places"))
        g.add(self.server.widget)

        page.append(label("Options", "header"))
        g = Group(page)
        self.ks = Gtk.Switch()
        self.ks.connect("state-set", self.on_killswitch)
        g.add(Row("Kill Switch", trail=self.ks).widget)
        self.on_demand = Row("Connect on Demand", value="", chevron=True, on_click=lambda: self.go("on-demand"))
        g.add(self.on_demand.widget)
        self.manage = Row("Manage Servers", value="", chevron=True, on_click=lambda: self.go("servers"))
        g.add(self.manage.widget)
        return page

    def build_places(self, height: int):
        page = self.page("places", "Server")
        self.search = Gtk.SearchEntry(css_classes=["search-field"], placeholder_text="Search", margin_bottom=10)
        self.search.connect("search-changed", self.on_search)
        page.append(self.search)
        self.places_height = height
        self.places = self.body(page, height, NAV + 30 + 10)

    def build_servers(self, height: int):
        page = self.page("servers", "Manage Servers")
        content = self.body(page, height, NAV)
        self.servers_group = Group(content)
        content.append(box(True, margin_top=14))
        g = Group(content)
        g.add(Row("Add Servers…", title_cls=("accent",), on_click=self.add_servers).widget)
        content.append(label("Mullvad: the WireGuard zip from your account. "
                             "Proton: one WireGuard file per server.", "footer", wrap=True, max_width_chars=44))
        content.append(label("Get Files", "header"))
        g = Group(content)
        for provider, url in GET.items():
            g.add(Row(f"{provider} VPN" if provider == "Proton" else provider,
                      extra=label(GLYPH_OUT, "chev", xalign=0.5, valign=Gtk.Align.CENTER),
                      on_click=lambda u=url: self.hide(then=lambda: spawn("xdg-open", u))).widget)

    def build_on_demand(self, height: int):
        page = self.page("on-demand", "Connect on Demand")
        content = self.body(page, height, NAV)
        g = Group(content)
        self.auto = Gtk.Switch()
        self.auto.connect("state-set", self.on_auto)
        g.add(Row("Connect on Demand", trail=self.auto).widget)
        content.append(label("Turns the VPN on when you join Wi-Fi that isn't trusted, and off again on "
                             "Wi-Fi that is.", "footer", wrap=True, max_width_chars=44))
        content.append(label("Trusted Networks", "header"))
        self.trusted_group = Group(content)

    # ── state ──

    def refresh(self):
        self.syncing = True
        s, state = status(), load_state()
        kind = "connecting" if self.busy else s["kind"]
        name = s["name"] if s["kind"] in ("on", "connecting", "silent", "bypassed") else None
        error = self.error if self.error and self.error[1] > time.monotonic() else None

        badge = self.hero.lead
        badge.set_label(GLYPH_OFF if self.busy == "" else GLYPHS.get(kind, GLYPH_WAIT))
        for cls, on in (("on", kind == "on"), ("alert", kind in ("silent", "bypassed", "blocked"))):
            (badge.add_css_class if on else badge.remove_css_class)(cls)
        if error:
            line = error[0]
        elif self.busy:
            line = "Connecting…"
        elif self.busy == "":
            line = "Disconnecting…"
        elif s["kind"] == "on":
            since = state.get("up_since")
            line = f"Connected · {fmt_clock(since)}" if since else "Connected"
        elif s["kind"] in ("connecting", "wait"):
            line = "Connecting…"
        elif s["kind"] == "silent":
            line = "Not responding · trying again"
        elif s["kind"] == "bypassed":
            line = "Not protected · reconnecting"
        elif s["kind"] == "blocked":
            line = "Disconnected · internet blocked"
        else:
            line = "Not connected"
        self.hero.sub.set_label(line)
        self.hero.sub.set_tooltip_text(error[0] if error else None)
        (self.hero.sub.add_css_class if error or kind in ("silent", "bypassed", "blocked") else
         self.hero.sub.remove_css_class)("error")
        on = (s["kind"] != "off" or bool(self.busy)) and self.busy != ""
        self.power.set_state(on)
        self.power.set_active(on)
        ps = profiles()
        self.power.set_sensitive(self.busy is None and bool(ps))

        # where the internet sees you: the VPN's exit while on, your own connection while off
        if self.busy is None and s["kind"] in ("on", "off") and self.exit_for != (name,):
            self.ask_exit(name, state)
        if self.busy is not None or s["kind"] not in ("on", "off"):
            where, ip = "—", "—"
        elif self.exit is None:
            where, ip = "Checking…", "—"
        elif self.exit is False:
            where, ip = "Offline", "—"
        else:
            where, ip = place(self.exit) or "Unknown", self.exit["ip"]
        self.location.value.set_label(where)
        self.address.value.set_label(ip)

        # the server row: where switching on goes, or where you are
        key = self.busy or (state.get("location") if s["kind"] != "off" else None) or target()
        if s["kind"] != "off" and not self.busy and s["name"] not in resolve(key):
            key = f"server/{s['name']}"
        servers = resolve(key)
        p = profile(servers[0]) if servers else None
        if p:
            self.server.title.set_label(key_title(key))
            self.server.lead.set_label(GLYPH_HOME if p["own"] else flag(p["cc"]) or GLYPH_EARTH)
            self.server.value.set_label("" if p["own"] else p["provider"])
        else:
            self.server.title.set_label("Choose a Server")
            self.server.lead.set_label(GLYPH_EARTH)
            self.server.value.set_label("")
        self.here = key

        ks, auto = bool(state.get("killswitch")), bool(state.get("auto", True))
        self.ks.set_state(ks)
        self.ks.set_active(ks)
        self.auto.set_state(auto)
        self.auto.set_active(auto)
        self.on_demand.value.set_label("On" if auto else "Off")
        self.manage.value.set_label(str(len(ps)) if ps else "None")

        page = self.stack.get_visible_child_name()
        if page == "places":
            self.fill_places()
            self.mark_places()
        elif page == "servers":
            self.fill_servers()
        elif page == "on-demand":
            self.fill_trusted(state.get("trusted", []))
        self.syncing = False

    def ask_exit(self, name, state):
        self.exit_for = (name,)
        cached = state.get("exit", {})
        if cached.get("for") == name and time.time() - cached.get("at", 0) < EXIT_FRESH:
            self.exit = cached
            return
        self.exit = None
        in_background(lambda: remember_exit(name), lambda info: self.got_exit(name, info))

    def got_exit(self, name, info):
        if self.exit_for == (name,):
            self.exit = info or False
            self.refresh()

    def got_wifi(self, ssid):
        self.ssid = ssid
        self.refresh()

    def run_action(self, busy: str, fn, *args):
        """Connecting takes a moment (pinging, wg-quick): do it off the main loop."""
        if self.busy is not None:
            return
        self.busy, self.error = busy, None
        self.refresh()
        in_background(lambda: fn(*args), self.action_done)

    def action_done(self, err):
        self.busy = None
        self.exit_for = ()  # the address changed: look again
        self.error = (err, time.monotonic() + ERROR_FOR) if err else None
        self.refresh()

    # ── handlers ──

    def on_power(self, _switch, on):
        if self.syncing:
            return False
        if on == (status()["kind"] != "off") or self.busy is not None:
            return True  # already so (or busy): nothing to do
        if not on:
            self.run_action("", disconnect)
        elif key := target():
            self.run_action(key, connect_to, key)
        return True  # the switch follows the tunnel, not the click

    def pick(self, key: str):
        """Choosing a place connects there, and shows it on the main page."""
        s = status()
        self.go("main")
        if s["kind"] in ("on", "connecting") and s["name"] in resolve(key):
            save_state(location=key)
            self.refresh()
            return
        self.run_action(key, connect_to, key)

    def on_killswitch(self, _switch, on):
        if self.syncing:
            return False
        if on == bool(load_state().get("killswitch")):
            return True
        err = set_killswitch(on)
        if err and on:
            save_state(killswitch=None)
        self.error = (err, time.monotonic() + ERROR_FOR) if err else None
        self.refresh()
        return True

    def on_auto(self, _switch, on):
        if not self.syncing and on != bool(load_state().get("auto", True)):
            save_state(auto=on)
            self.refresh()
        return True

    # ── adding and removing (each asks for a password: the panel steps aside, then comes back) ──

    def add_servers(self):
        self.hide(then=self.pick_files)

    def pick_files(self):
        wanted = Gtk.FileFilter(name="WireGuard configs (.conf, .zip)")
        for pattern in ("*.conf", "*.zip"):
            wanted.add_pattern(pattern)
        filters = Gio.ListStore.new(Gtk.FileFilter)
        filters.append(wanted)
        dialog = Gtk.FileDialog(title="Add VPN Servers", filters=filters, default_filter=wanted)
        downloads = GLib.get_user_special_dir(GLib.UserDirectory.DIRECTORY_DOWNLOAD)
        if downloads:
            dialog.set_initial_folder(Gio.File.new_for_path(downloads))
        dialog.open_multiple(None, None, self.picked)

    def picked(self, dialog, result):
        try:
            files = dialog.open_multiple_finish(result)
            paths = [p for p in (files.get_item(i).get_path() for i in range(files.get_n_items())) if p]
        except GLib.Error:
            paths = []
        if paths:
            in_background(lambda: import_files(paths), lambda r: self.after_password(r[1], "add", len(r[0])))
        else:
            self.show(["servers"])

    def on_remove(self, ident: str, names: list[str]):
        if self.armed != ident:  # the first click turns − into "Remove"; the second removes
            self.armed = ident
            self.servers_listed = None
            self.refresh()
            return
        self.hide(then=lambda: in_background(lambda: remove_profiles(names),
                                             lambda err: self.after_password(err, "remove")))

    def after_password(self, err: str | None, what: str, added: int = 0):
        if added and err:  # some went in, some weren't configs
            notify(f"Added {added} server{'s' * (added != 1)}", err)
        elif err and err != "Cancelled":
            notify(f"Couldn't {what} VPN servers", err, "dialog-warning-symbolic")
        self.show(["servers"])
