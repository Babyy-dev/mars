"""The Wi-Fi panel's Hotspot page: on/off, the name and password (and a QR code to join
with), whether clients go through the VPN, who's connected, and blocking a device.
hotspot.py does the work."""

import threading
import time

from gi.repository import Gdk, Gio, GLib, Gtk

from mars_shell.shared.lightbox import Lightbox
from mars_shell.shared.rows import Group, InlineEdit, Row, box, label
from mars_shell.shared.spinner import Spinner

from . import hotspot
from .iwd import band, duration
from .look import (GLYPH_DEVICE, GLYPH_EYE, GLYPH_EYE_OFF, GLYPH_HOTSPOT, GLYPH_LAPTOP, LINK_MAIN_MS,
                   LINK_MS, QR_BIG)
from .qr import QrCode

START_WAIT = 8  # s after asking systemd before an absent state.json counts as "didn't start"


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

    def build_hotspot(self):
        page = self.pages.page("hotspot", "Hotspot")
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
        self.hs_status = label("", "footer", "error", wrap=True, max_width_chars=40, visible=False)
        page.append(self.hs_status)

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
        self.poll_hotspot(now=True)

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
            GLib.idle_add(self.got_hotspot, st, found)
        threading.Thread(target=work, daemon=True).start()

    def got_hotspot(self, st, found):
        self.hs_polling = False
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

        self.hs_dev_head.set_visible(on)
        self.hs_devices.box.set_visible(on and bool(self.hs_clients))
        self.hs_none.set_visible(on and not self.hs_clients)
        blocked = s.get("blocked", [])
        self.hs_blocked_head.set_visible(bool(blocked))
        self.hs_blocked.box.set_visible(bool(blocked))
        key = ([(c["mac"], c["name"], c["ip"], c["seconds"] // 60, c["down"] >> 16, c["up"] >> 16)
                for c in self.hs_clients] if on else None, tuple(blocked), self.hs_armed)
        if key != self.hs_listed:
            self.hs_listed = key
            self.draw_devices(on, blocked)

    def draw_devices(self, on, blocked):
        self.hs_devices.clear()
        for c in self.hs_clients if on else []:
            laptop = any(w in c["name"].lower() for w in ("laptop", "book", "pc", "desktop", "mac", "thinkpad"))
            bits = [c["ip"], duration(c["seconds"]), f"↓ {hotspot.mib(c['down'])}  ↑ {hotspot.mib(c['up'])}"]
            armed = self.hs_armed == c["mac"]
            block = Gtk.Button(child=label("Block?" if armed else "Block", *(["danger"] if armed else []),
                                           width_chars=7, xalign=0.5),
                               css_classes=["plain"])
            block.connect("clicked", lambda _b, m=c["mac"]: self.block(m))
            row = Row(c["name"] or c["mac"].upper(), lead=GLYPH_LAPTOP if laptop else GLYPH_DEVICE,
                      sub=" · ".join(b for b in bits if b), trail=block, size="tall")
            row.sub.add_css_class("num")
            row.widget.set_tooltip_text(c["mac"].upper() + (f" · {c['dbm']} dBm" if c["dbm"] is not None else ""))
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

    def enlarge_qr(self):
        s = self.hs_settings
        if self.hs_lightbox is None:
            self.hs_big_qr = QrCode(scale=QR_BIG)
            hero = box(True, "qrtile", "big")
            hero.append(self.hs_big_qr)
            caption = box(True)
            self.hs_big_name = label("", "qrname", xalign=0.5)
            self.hs_big_pass = label("", "qrpass", "mono", xalign=0.5)
            caption.append(self.hs_big_name)
            caption.append(self.hs_big_pass)
            self.hs_lightbox = Lightbox(self, hero, caption)
        self.hs_big_qr.set_text(hotspot.join_uri(s["name"], s["password"]))
        self.hs_big_name.set_label(s["name"])
        self.hs_big_pass.set_label(s["password"])
        self.hs_lightbox.open(self.hs_qr_tile)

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
        self.hs_settings = new
        hotspot.save(self.hs_settings)  # a running hotspot restarts with them by itself
        self.hs_qr_for = None
        if self.hs_qr_wrap.get_visible():
            self.hs_qr_wrap.set_visible(False)
            self.toggle_qr()
        self.refresh()
        return ""

    def on_vpn_switch(self, _switch, on):
        if self.syncing or on == self.hs_settings.get("vpn", True):
            return False
        self.hs_settings = dict(self.hs_settings, vpn=on)
        hotspot.save(self.hs_settings)  # the root side moves the routes over; the AP stays up
        return False

    def block(self, mac: str):
        if self.hs_armed != mac:
            self.hs_armed = mac
            self.refresh()
            return
        self.hs_armed = None
        blocked = sorted(set(self.hs_settings.get("blocked", [])) | {mac})
        self.hs_settings = dict(self.hs_settings, blocked=blocked)
        hotspot.save(self.hs_settings)
        self.refresh()

    def unblock(self, mac: str):
        blocked = [m for m in self.hs_settings.get("blocked", []) if m != mac]
        self.hs_settings = dict(self.hs_settings, blocked=blocked)
        hotspot.save(self.hs_settings)
        self.refresh()

    def on_hide_hotspot(self):
        if self.hs_watch:
            self.hs_watch.cancel()
            self.hs_watch = None
        if self.hs_lightbox:
            self.hs_lightbox.close(now=True)
        self.cancel_edits()
        self.hs_edit_msg.set_visible(False)
        self.hs_reveal = False
        self.hs_armed = None
        self.hs_qr_wrap.set_visible(False)
        self.hs_listed = None
        self.hs_settings = None  # re-read next open (edited by hand, or by the other laptop's sync)

