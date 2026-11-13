"""The Wi-Fi panel's Hotspot page: on/off, whether clients go through the VPN and whether a
new device needs letting in, who's waiting, the name and password (and a QR code to join
with), guest passes (a password and QR code for one device each), who's connected, and
blocking a device. hotspot.py does the work."""

import threading
import time

from gi.repository import Gdk, Gio, GLib, Gtk

from mars_shell.shared.elastic import elastic
from mars_shell.shared.lightbox import Lightbox
from mars_shell.shared.motion import Grow
from mars_shell.shared.rows import Group, InlineEdit, Row, box, label
from mars_shell.shared.spinner import Spinner

from . import hotspot
from .iwd import band, duration
from .look import (GLYPH_DEVICE, GLYPH_EYE, GLYPH_EYE_OFF, GLYPH_HOTSPOT, GLYPH_LAPTOP, GLYPH_QR,
                   HOTSPOT_MAX, LINK_MAIN_MS,
                   LINK_MS, QR_BIG)
from .qr import QrCode

START_WAIT = 8  # s after asking systemd before an absent state.json counts as "didn't start"
LAPTOP_WORDS = ("laptop", "book", "pc", "desktop", "mac", "thinkpad")


def device_glyph(name: str) -> str:
    return GLYPH_LAPTOP if any(w in name.lower() for w in LAPTOP_WORDS) else GLYPH_DEVICE


def expires_in(seconds: float) -> str:
    if seconds >= 3600:
        return f"Expires in {round(seconds / 3600)} h"
    return f"Expires in {max(1, int(seconds // 60))} min"


class HotspotPage:
    """Part of WifiPanel (panel.py): the hotspot page, and the hotspot row on the main page."""

    def init_hotspot(self):
        self.hs = {"state": "off"}       # hotspot.state()
        self.hs_clients = []
        self.hs_settings = None
        self.hs_asked = None             # ("start"|"stop", monotonic): until state.json agrees
        self.hs_error = None             # (message, until)
        self.hs_reveal = False
        self.hs_qr_for = None            # (name, password) the QR texture is of
        self.hs_armed = None             # MAC after one click on Block
        self.hs_listed = None
        self.hs_polling = False          # a poll is out; hs_again: another was asked for meanwhile
        self.hs_again = False
        self.hs_polled_at = 0.0
        self.hs_watch = None             # state.json, while open
        self.hs_conf_watch = None        # the settings (the bar's doorbell changes them too), while open
        self.hs_bound = {}               # hotspot.bound(): which device each pass went to
        self.hs_pass_armed = None        # pass id after one click on Remove
        self.hs_passes_listed = None
        self.hs_pass_buttons = {}        # pass id -> its row's QR glyph (where its code flies out from)
        self.hs_wait_listed = None

    def build_hotspot(self):
        nav = self.pages.page("hotspot", "Hotspot")
        page = box(True)  # under the navbar, scrolling once it's more than the screen has room for
        nav.append(elastic(Gtk.ScrolledWindow(child=page, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                              propagate_natural_height=True, max_content_height=HOTSPOT_MAX)))
        g = Group(page)
        self.hs_switch = Gtk.Switch()
        self.hs_switch.connect("state-set", self.on_hotspot_switch)
        self.hs_spinner = Spinner(valign=Gtk.Align.CENTER)
        self.hs_hero = Row("Personal Hotspot", lead=GLYPH_HOTSPOT, lead_cls="badge", sub="Off", size="tall",
                           trail=self.hs_switch, extra=self.hs_spinner, title_cls=("strong",))
        self.hs_hero.sub.add_css_class("num")
        g.add(self.hs_hero.widget)
        self.hs_vpn = Gtk.Switch(valign=Gtk.Align.CENTER)
        self.hs_vpn.connect("state-set", self.on_vpn_switch)
        g.add(Row("Through VPN", trail=self.hs_vpn).widget)
        self.hs_approve = Gtk.Switch(valign=Gtk.Align.CENTER)
        self.hs_approve.connect("state-set", self.on_approve_switch)
        g.add(Row("Approve New Devices", trail=self.hs_approve).widget)
        self.hs_status = label("", "footer", "error", wrap=True, max_width_chars=40, visible=False)
        page.append(self.hs_status)

        # the rest only means something while it runs: folded away while it's off
        rest = box(True)
        self.hs_fold = Grow(rest)
        page.append(self.hs_fold)
        page = rest

        # joined with the main password, no further than the laptop until let in
        self.hs_wait_head = label("Waiting to Join", "header")
        page.append(self.hs_wait_head)
        self.hs_wait = Group(page)

        page.append(label("Network", "header"))
        g = self.hs_net = Group(page)
        # each value is edited where it shows (InlineEdit): Return or clicking away saves
        self.hs_name = Row("Name", value="", on_click=lambda: self.hs_name_edit.begin(self.hs_settings["name"]))
        self.hs_name_edit = InlineEdit(self.hs_name, lambda t: self.save_hotspot(name=t.strip()),
                                       on_error=self.edit_failed, max_length=32)
        g.add(self.hs_name.widget)
        self.hs_eye = Gtk.Button(child=label(GLYPH_EYE, xalign=0.5), css_classes=["icon"],
                                 tooltip_text="Show the password", valign=Gtk.Align.CENTER, margin_start=6)
        self.hs_eye.connect("clicked", lambda _b: self.toggle_reveal())
        # while the password is edited (shown as typed), the eye gives way to making one up;
        # it doesn't take focus, so pressing it doesn't count as clicking away
        self.hs_random = Gtk.Button(child=label("Random"), css_classes=["plain"], focus_on_click=False,
                                    tooltip_text="Make up a new password", visible=False, margin_start=6)
        self.hs_random.connect("clicked", lambda _b: self.hs_pass_edit.set_text(hotspot.new_password()))
        extra = box(False)
        extra.append(self.hs_eye)
        extra.append(self.hs_random)
        self.hs_pass = Row("Password", value="", value_cls=("mono",), extra=extra, on_click=self.edit_password)
        self.hs_pass_edit = InlineEdit(self.hs_pass, lambda t: self.save_hotspot(password=t),
                                       on_done=self.password_done, on_error=self.edit_failed, mono=True,
                                       max_length=63)
        g.add(self.hs_pass.widget)
        self.hs_qr_row = Row("Show QR Code", title_cls=("accent",), on_click=self.toggle_qr)
        g.add(self.hs_qr_row.widget)
        self.hs_edit_msg = label("", "footer", "error", wrap=True, max_width_chars=40, visible=False)
        page.append(self.hs_edit_msg)

        # the QR code; clicked, it flies out full screen (bright, for a phone across the room)
        self.hs_qr = QrCode()
        self.hs_qr_tile = tile = box(True, "qrtile", halign=Gtk.Align.CENTER,
                                     cursor=Gdk.Cursor.new_from_name("pointer"))
        tile.append(self.hs_qr)
        click = Gtk.GestureClick()
        click.connect("released", lambda *_: self.enlarge_qr())
        tile.add_controller(click)
        self.hs_qr_wrap = box(True, visible=False, margin_top=12)
        self.hs_qr_wrap.append(tile)
        self.hs_lightbox = None  # made on the first click
        self.hs_qr_wrap.append(label("Scan to join", "footer", "qrcaption", xalign=0.5))
        page.append(self.hs_qr_wrap)

        page.append(label("Guest Passes", "header"))
        self.hs_passes = Group(page)
        page.append(label("Each pass works on one device only.", "footer"))

        self.hs_dev_head = label("Devices", "header")
        page.append(self.hs_dev_head)
        self.hs_devices = Group(page)
        self.hs_none = label("No devices connected", "footer")
        page.append(self.hs_none)
        self.hs_blocked_head = label("Blocked", "header")
        page.append(self.hs_blocked_head)
        self.hs_blocked = Group(page)

    # ── reading ──

    def on_show_hotspot(self):
        """Read the state now, and whenever root's side writes it: the hotspot starting or
        stopping (from here, the launcher, a failure) shows at once without polling for it."""
        self.hs_polled_at = 0.0
        self.hs_watch = Gio.File.new_for_path(str(hotspot.STATE)).monitor_file(Gio.FileMonitorFlags.NONE, None)
        self.hs_watch.connect("changed", lambda *_: self.poll_hotspot(now=True))
        # the settings too: Allow or Block on the doorbell's notification changes them
        self.hs_conf_watch = Gio.File.new_for_path(str(hotspot.SETTINGS)).monitor_file(
            Gio.FileMonitorFlags.WATCH_MOVES, None)
        self.hs_conf_watch.connect("changed", self.on_settings_changed)
        self.poll_hotspot(now=True)

    def on_settings_changed(self, _mon, _file, _other, event):
        if event != Gio.FileMonitorEvent.DELETED:  # saves replace the file: it's never missing
            self.hs_settings = hotspot.load()
            self.refresh()

    def poll_hotspot(self, now: bool = False):
        """The state, and who's on it (iw, off the main thread): every LINK_MS on the hotspot
        page, every LINK_MAIN_MS elsewhere while it's on or changing, never while it's off
        (state.json is watched for that)."""
        if not self.shown:
            return
        if self.hs_polling:
            self.hs_again = self.hs_again or now
            return
        page = self.pages.current
        if not now:
            if page != "hotspot" and not self.hs_asked and self.hs.get("state") == "off":
                return
            gap = LINK_MS if page == "hotspot" else LINK_MAIN_MS
            if time.monotonic() - self.hs_polled_at < gap / 1000 - 0.2:
                return
        self.hs_polling = True
        self.hs_polled_at = time.monotonic()

        def work():
            st = hotspot.state()
            found = hotspot.clients() if st.get("state") == "on" else []
            GLib.idle_add(self.got_hotspot, st, found, hotspot.bound())
        threading.Thread(target=work, daemon=True).start()

    def got_hotspot(self, st, found, used):
        self.hs_polling = False
        self.hs_bound = used
        if self.hs_again:
            self.hs_again = False
            self.poll_hotspot(now=True)
        if self.hs_asked:
            verb, at = self.hs_asked
            running = st.get("state") != "off"
            if running == (verb == "start"):
                self.hs_asked = None
            elif time.monotonic() - at > START_WAIT:
                self.hs_asked = None
                if verb == "start":
                    self.hotspot_failed("Couldn't start")
        self.hs, self.hs_clients = st, found
        self.refresh()
        return GLib.SOURCE_REMOVE

    def hs_running(self) -> bool:
        if self.hs_asked:
            return self.hs_asked[0] == "start"
        return self.hs.get("state") != "off"

    def hotspot_summary(self) -> str:
        """The main page's row value."""
        if not self.hs_running():
            return "Off"
        st = self.hs.get("state")
        if st == "on":
            if waiting := len(self.hs.get("pending", [])):
                return f"On · {waiting} waiting"
            n = len(self.hs_clients)
            return f"On · {n} device{'s' if n != 1 else ''}" if n else "On"
        return {"waiting": "Paused", "error": "Problem"}.get(st, "Starting…")

    # ── drawing ──

    def draw_hotspot(self):
        if self.hs_settings is None:
            self.hs_settings = hotspot.load()
        st, running = self.hs.get("state"), self.hs_running()
        on = running and st == "on"
        sub = "Off"
        if running:
            if st == "on":
                bits = [band(self.hs.get("freq", 0)), hotspot.generation(self.hs.get("mode")),
                        f"Channel {self.hs.get('channel', '?')}"]
                sub = " · ".join(b for b in bits if b)
            elif st == "waiting":
                sub = "Waiting for Wi-Fi"
            elif st == "error":
                sub = "Not running"
            else:
                sub = "Starting…" if not (self.hs_asked and self.hs_asked[0] == "stop") else "Stopping…"
        self.hs_hero.sub.set_label(sub)
        self.hs_fold.set_open(running)
        (self.hs_hero.lead.add_css_class if on else self.hs_hero.lead.remove_css_class)("on")
        busy = running and st not in ("on", "waiting", "error")
        self.hs_spinner.set_visible(busy)
        self.hs_spinner.set_spinning(busy)
        self.hs_switch.set_state(running)
        self.hs_switch.set_active(running)

        error = None
        if self.hs_error and self.hs_error[1] > time.monotonic():
            error = self.hs_error[0]
        elif running and st == "error":
            error = self.hs.get("detail") or "Something went wrong"
        self.hs_status.set_visible(bool(error))
        if error:
            self.hs_status.set_label(error)

        s = self.hs_settings
        self.hs_name.value.set_label(s["name"])
        self.hs_pass.value.set_label(s["password"] if self.hs_reveal else "•" * min(len(s["password"]), 12))
        self.hs_eye.get_child().set_label(GLYPH_EYE_OFF if self.hs_reveal else GLYPH_EYE)
        self.hs_qr_row.title.set_label("Hide QR Code" if self.hs_qr_wrap.get_visible() else "Show QR Code")
        self.hs_vpn.set_state(s.get("vpn", True))
        self.hs_vpn.set_active(s.get("vpn", True))
        self.hs_approve.set_state(s["approve"])
        self.hs_approve.set_active(s["approve"])

        # the root side catches up with an Allow or Block within a second: not back meanwhile
        decided = set(s["allowed"]) | set(s["blocked"])
        pending = [w for w in self.hs.get("pending", []) if w["mac"] not in decided] if on else []
        waiting = {w["mac"] for w in pending}
        self.hs_wait_head.set_visible(bool(pending))
        self.hs_wait.box.set_visible(bool(pending))
        key = tuple((w["mac"], w["name"]) for w in pending)
        if key != self.hs_wait_listed:
            self.hs_wait_listed = key
            self.draw_waiting(pending)

        passes = hotspot.live_passes(s, self.hs_bound)
        here = {c["mac"] for c in self.hs_clients} if on else set()
        key = ([(g["id"], (self.hs_bound.get(g["id"]) or {}).get("mac") in here,
                 str((self.hs_bound.get(g["id"]) or {}).get("name")), int(g["made"] + hotspot.PASS_TTL - time.time()) // 60)
                for g in passes], self.hs_pass_armed)
        if key != self.hs_passes_listed:
            self.hs_passes_listed = key
            self.draw_passes(passes, here)

        joined = [c for c in self.hs_clients if c["mac"] not in waiting] if on else []
        self.hs_dev_head.set_visible(on)
        self.hs_devices.box.set_visible(on and bool(joined))
        self.hs_none.set_visible(on and not joined)
        blocked = s.get("blocked", [])
        self.hs_blocked_head.set_visible(bool(blocked))
        self.hs_blocked.box.set_visible(bool(blocked))
        guests = {b.get("mac") for b in self.hs_bound.values()}
        key = ([(c["mac"], c["name"], c["ip"], c["seconds"] // 60, c["down"] >> 16, c["up"] >> 16, c["mac"] in guests)
                for c in joined], tuple(blocked), self.hs_armed)
        if key != self.hs_listed:
            self.hs_listed = key
            self.draw_devices(joined, blocked, guests)

    def draw_waiting(self, pending):
        self.hs_wait.clear()
        for w in pending:
            buttons = box(False, spacing=6)
            block = Gtk.Button(child=label("Block"), css_classes=["plain"])
            block.connect("clicked", lambda _b, m=w["mac"]: self.block(m, now=True))
            allow = Gtk.Button(child=label("Allow"), css_classes=["primary"])
            allow.connect("clicked", lambda _b, m=w["mac"]: self.allow(m))
            buttons.append(block)
            buttons.append(allow)
            row = Row(w["name"] or "Unnamed device", lead=device_glyph(w["name"]), sub=w["mac"].upper(),
                      trail=buttons, size="tall")
            row.sub.add_css_class("num")
            self.hs_wait.add(row.widget, indent=True)

    def draw_passes(self, passes, here):
        """Each pass: unused (click: its QR code, to scan) or whose it became; then a new one."""
        self.hs_passes.clear()
        self.hs_pass_buttons = {}
        now = time.time()
        for g in passes:
            used = self.hs_bound.get(g["id"])
            armed = self.hs_pass_armed == g["id"]
            remove = Gtk.Button(child=label("Remove?" if armed else "Remove", *(["danger"] if armed else []),
                                            width_chars=7, xalign=0.5), css_classes=["plain"])
            remove.connect("clicked", lambda _b, i=g["id"]: self.remove_pass(i))
            if used:
                name = used.get("name") or used["mac"].upper()
                sub = "Connected" if used["mac"] in here else f"Joined {duration(int(now - used.get('at', now)))} ago"
                row = Row(name, lead=device_glyph(name), sub=sub, trail=remove, size="tall")
            else:  # clicked: its code, flying out of the QR glyph
                row = Row("Not used yet", lead=GLYPH_QR, sub=expires_in(g["made"] + hotspot.PASS_TTL - now),
                          trail=remove, size="tall")
                row.widget.set_tooltip_text("Show its QR code")
                self.hs_pass_buttons[g["id"]] = row.lead
                click = Gtk.GestureClick()
                click.connect("released", lambda *_, x=g, w=row.lead: self.show_pass(x, w))
                row.widget.add_controller(click)
                row.widget.add_css_class("click")
            row.sub.add_css_class("num")
            self.hs_passes.add(row.widget, indent=True)
        self.hs_passes.add(Row("New Guest Pass", title_cls=("accent",), on_click=self.new_pass).widget)

    def draw_devices(self, joined, blocked, guests):
        self.hs_devices.clear()
        for c in joined:
            laptop = device_glyph(c["name"]) == GLYPH_LAPTOP
            # what matters first: if it's cut short, it's the address that goes (the tooltip has it)
            bits = [f"↓ {hotspot.mib(c['down'])}  ↑ {hotspot.mib(c['up'])}", c["ip"]]
            armed = self.hs_armed == c["mac"]
            block = Gtk.Button(child=label("Block?" if armed else "Block", *(["danger"] if armed else []),
                                           width_chars=6, xalign=0.5),
                               css_classes=["plain"])
            block.connect("clicked", lambda _b, m=c["mac"]: self.block(m))
            row = Row(c["name"] or c["mac"].upper(), lead=GLYPH_LAPTOP if laptop else GLYPH_DEVICE,
                      sub=" · ".join(b for b in bits if b), trail=block, size="tall")
            row.sub.add_css_class("num")
            tip = [c["ip"], c["mac"].upper(), "Guest pass" if c["mac"] in guests else "", f"Connected {duration(c['seconds'])}",
                   f"{c['dbm']} dBm" if c["dbm"] is not None else ""]
            row.widget.set_tooltip_text(" · ".join(t for t in tip if t))
            self.hs_devices.add(row.widget, indent=True)
        self.hs_blocked.clear()
        for mac in blocked:
            unblock = Gtk.Button(child=label("Unblock"), css_classes=["plain"])
            unblock.connect("clicked", lambda _b, m=mac: self.unblock(m))
            row = Row(mac.upper(), trail=unblock, title_cls=("mono",))
            self.hs_blocked.add(row.widget)

    # ── actions ──

    def hotspot_failed(self, msg: str):
        self.hs_error = (msg, time.monotonic() + 10)
        self.refresh()

    def on_hotspot_switch(self, _switch, on):
        if self.syncing:
            return False
        if on:
            self.hs_settings = hotspot.load()  # makes them the first time
        verb = "start" if on else "stop"
        self.hs_asked = (verb, time.monotonic())
        self.hs_error = None

        def done(err):
            if err:
                self.hs_asked = None
                self.hotspot_failed(err)
            self.poll_hotspot()
        hotspot.systemctl(verb, done)
        self.refresh()
        return True  # the switch follows the service, not the click

    def toggle_reveal(self):
        self.hs_reveal = not self.hs_reveal
        self.refresh()

    def toggle_qr(self):
        showing = not self.hs_qr_wrap.get_visible()
        if showing:
            s = self.hs_settings
            if self.hs_qr_for != (s["name"], s["password"]):
                if not self.hs_qr.set_text(hotspot.join_uri(s["name"], s["password"])):
                    self.hotspot_failed("Couldn't make the QR code")
                    return
                self.hs_qr_for = (s["name"], s["password"])
                if self.hs_lightbox:
                    self.hs_big_qr.set_text(hotspot.join_uri(s["name"], s["password"]))
                    self.hs_big_name.set_label(s["name"])
                    self.hs_big_pass.set_label(s["password"])
        self.hs_qr_wrap.set_visible(showing)
        self.refresh()

    def enlarge_qr(self, password: str | None = None, source: Gtk.Widget | None = None, note: str = ""):
        """Full screen: the main password's code (from the small one), or a guest pass's."""
        s = self.hs_settings
        password = password or s["password"]
        if self.hs_lightbox is None:
            self.hs_big_qr = QrCode(scale=QR_BIG)
            hero = box(True, "qrtile", "big")
            hero.append(self.hs_big_qr)
            caption = box(True)
            self.hs_big_name = label("", "qrname", xalign=0.5)
            self.hs_big_pass = label("", "qrpass", "mono", xalign=0.5)
            self.hs_big_note = label("", "footer", "qrcaption", xalign=0.5)
            caption.append(self.hs_big_name)
            caption.append(self.hs_big_pass)
            caption.append(self.hs_big_note)
            self.hs_lightbox = Lightbox(self, hero, caption)
        if not self.hs_big_qr.set_text(hotspot.join_uri(s["name"], password)):
            self.hotspot_failed("Couldn't make the QR code")
            return
        self.hs_big_name.set_label(s["name"])
        self.hs_big_pass.set_label(password)
        self.hs_big_note.set_label(note)
        self.hs_big_note.set_visible(bool(note))
        self.hs_lightbox.open(source or self.hs_qr_tile)

    def edit_password(self):
        self.hs_eye.set_visible(False)
        self.hs_random.set_visible(True)
        self.hs_pass_edit.begin(self.hs_settings["password"])

    def password_done(self):
        self.hs_random.set_visible(False)
        self.hs_eye.set_visible(True)

    def editing_hotspot(self) -> bool:
        return self.hs_name_edit.editing or self.hs_pass_edit.editing

    def cancel_edits(self):
        self.hs_name_edit.cancel()
        self.hs_pass_edit.cancel()
        self.hs_edit_msg.set_visible(False)

    def edit_failed(self, why: str):
        self.hs_edit_msg.set_label(why)
        self.hs_edit_msg.set_visible(True)

    def save_hotspot(self, **change) -> str:
        """An InlineEdit's commit: "" once saved, or why not."""
        new = dict(self.hs_settings, **change)
        if why := hotspot.check(new["name"], new["password"]):
            return why
        self.hs_edit_msg.set_visible(False)
        self.hs_settings = hotspot.edit(lambda d: d.update(change))  # a running hotspot restarts with them
        self.hs_qr_for = None
        if self.hs_qr_wrap.get_visible():
            self.hs_qr_wrap.set_visible(False)
            self.toggle_qr()
        self.refresh()
        return ""

    def on_vpn_switch(self, _switch, on):
        if self.syncing or on == self.hs_settings.get("vpn", True):
            return False
        self.hs_settings = hotspot.edit(lambda d: d.update(vpn=on))  # the root side moves the routes; the AP stays up
        return False

    def on_approve_switch(self, _switch, on):
        if self.syncing or on == self.hs_settings["approve"]:
            return False
        self.hs_settings = hotspot.edit(lambda d: d.update(approve=on))
        self.refresh()
        return False

    def allow(self, mac: str):
        self.hs_settings = hotspot.allow(mac)
        self.hs["pending"] = [w for w in self.hs.get("pending", []) if w["mac"] != mac]  # before root says so
        self.refresh()

    def block(self, mac: str, now: bool = False):
        """now: no second click (a device waiting to join, which hasn't been let in)."""
        if not now and self.hs_armed != mac:
            self.hs_armed = mac
            self.refresh()
            return
        self.hs_armed = None
        self.hs_settings = hotspot.block(mac)
        self.hs["pending"] = [w for w in self.hs.get("pending", []) if w["mac"] != mac]
        self.refresh()

    def unblock(self, mac: str):
        self.hs_settings = hotspot.edit(lambda d: d.update(blocked=[m for m in d["blocked"] if m != mac]))
        self.refresh()

    def new_pass(self):
        """A pass, saved (the root side takes it at once) and shown full screen to scan."""
        made = hotspot.new_pass()

        def change(d):
            d["passes"] = hotspot.live_passes(d, hotspot.bound()) + [made]  # expired ones go
        self.hs_settings = hotspot.edit(change)
        self.refresh()
        GLib.idle_add(self.show_new_pass, made["id"])

    def show_new_pass(self, pass_id):
        """Once the list is drawn with it: its QR code, from its row's button."""
        for g in self.hs_settings["passes"]:
            if g["id"] == pass_id:
                self.show_pass(g, self.hs_pass_buttons.get(pass_id))
        return GLib.SOURCE_REMOVE

    def show_pass(self, g: dict, source: Gtk.Widget | None):
        self.enlarge_qr(g["password"], source, "Guest pass · works on one device")

    def remove_pass(self, pass_id: str):
        """Two clicks; a device that joined with it is sent off (the root side does that)."""
        if self.hs_pass_armed != pass_id:
            self.hs_pass_armed = pass_id
            self.refresh()
            return
        self.hs_pass_armed = None
        self.hs_settings = hotspot.edit(lambda d: d.update(passes=[g for g in d["passes"] if g["id"] != pass_id]))
        self.refresh()

    def on_hide_hotspot(self):
        for watch in (self.hs_watch, self.hs_conf_watch):
            if watch:
                watch.cancel()
        self.hs_watch = self.hs_conf_watch = None
        self.hs_pass_armed = None
        self.hs_passes_listed = self.hs_wait_listed = None
        if self.hs_lightbox:
            self.hs_lightbox.close(now=True)
        self.cancel_edits()
        self.hs_edit_msg.set_visible(False)
        self.hs_reveal = False
        self.hs_armed = None
        self.hs_qr_wrap.set_visible(False)
        self.hs_listed = None
        self.hs_settings = None  # re-read next open (edited by hand, or by the other laptop's sync)

