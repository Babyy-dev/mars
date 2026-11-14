"""What the Wi-Fi panel's clicks do, and its answers to iwd's agent calls."""

import time

from gi.repository import GLib

from mars_shell.shared import menu
from mars_shell.shared.spawn import launch

from .iwd import (ADAPTER, CANCELED, DEVICE, ERROR_FOR, JOIN_TIMEOUT, KNOWN, NETWORK, SIGN_IN_URL, STATION,
                  WPS, WPS_TIMEOUT, prop, remote_error)


class Actions:
    """Part of WifiPanel (panel.py): joins and the password they may need, the switches,
    Disconnect / Forget, hidden networks and WPS."""

    # ── doing ──

    def open_details(self, path, came_from: str = "main"):
        if not path:
            return
        self.detail, self.detail_from = path, came_from
        self.go("details")

    def fail(self, msg: str):
        self.error = (msg, time.monotonic() + ERROR_FOR)
        self.refresh()

    def join(self, path: str, note: str | None = None):
        s = self.read()
        if path == s.connected and s.state in ("connected", "roaming"):
            self.open_details(path)
            return
        if self.asking and self.asking[0] != path:
            self.cancel_ask()
        if self.joining == path:
            return
        self.joining, self.ask_note = path, note
        self.errors.pop(path, None)
        self.listed = None
        self.refresh()
        self.iwd.call(path, NETWORK, "Connect", None, lambda _r, e: self.joined(path, e), timeout=JOIN_TIMEOUT)

    def joined(self, path, err):
        gave, self.gave = self.gave == path, None
        if self.joining == path:
            self.joining = None
        self.listed = None
        if err is not None:
            name = remote_error(err).rpartition(".")[2]
            if name in ("Aborted", "Canceled", "InProgress", "Busy") and not gave:
                self.refresh()
                return
            if gave and name in ("Failed", "Aborted", "Timeout"):
                self.join(path, note="That password didn't work. Try again.")  # iwd asks again
                return
            msg = {"NotConfigured": "Enterprise network: needs setup first",
                   "NotSupported": "iwd can't join this kind of network",
                   "InvalidFormat": "Passwords are 8 to 63 characters",
                   "NotFound": "Out of range", "NoAgent": "Couldn't ask for a password",
                   "AlreadyConnected": None}.get(name, "Couldn't join")
            if msg:
                self.errors[path] = (msg, time.monotonic() + ERROR_FOR)
        self.refresh()

    def on_agent(self, method, args, invocation):
        if method == "RequestPassphrase":
            path = args[0]
            if self.hidden is not None:  # a hidden join brings its password along
                password = self.hidden[1]
                if password:
                    invocation.return_value(GLib.Variant("(s)", (password,)))
                else:
                    invocation.return_dbus_error(CANCELED, "no password")
                    self.hidden_msg.set_label("That network needs a password.")
                    self.hidden_msg.add_css_class("error")
                return
            if not self.shown or (self.joining and self.joining != path):
                invocation.return_dbus_error(CANCELED, "not now")  # not a join started here
                return
            self.cancel_ask()
            self.asking = (path, invocation)
            self.ask_entry.set_text("")
            self.ask_msg.set_label(self.ask_note or "")
            self.ask_msg.set_visible(bool(self.ask_note))
            (self.ask_msg.add_css_class if self.ask_note else self.ask_msg.remove_css_class)("error")
            self.joining = self.joining or path
            if self.pages.current != "main":
                self.go("main")
            self.listed = None
            self.refresh()
            self.ask_entry.grab_focus()
            GLib.idle_add(self.reveal_ask)
        elif method == "Cancel":
            if self.asking:
                self.asking = None
                self.listed = None
                self.refresh()
            invocation.return_value(None)
        elif method == "Release":
            invocation.return_value(None)
        else:  # 802.1X credentials: not handled here (yet)
            invocation.return_dbus_error(CANCELED, "enterprise networks aren't supported here")

    def reveal_ask(self):
        """Scroll the list so the password field (and its note) shows, row included."""
        ok, bounds = self.ask.compute_bounds(self.list)
        if ok:  # from its network's row (48 px above it) to its bottom
            self.glide.into_view(bounds.get_y() - 48, bounds.get_y() + bounds.get_height())
        return GLib.SOURCE_REMOVE

    def answer(self):
        password = self.ask_entry.get_text()
        if not self.asking or not password:
            return
        path, invocation = self.asking
        self.asking, self.gave = None, path
        self.ask_entry.set_text("")
        invocation.return_value(GLib.Variant("(s)", (password,)))
        self.listed = None
        self.refresh()

    def cancel_ask(self):
        if self.asking:
            _path, invocation = self.asking
            self.asking = None
            self.listed = None
            invocation.return_dbus_error(CANCELED, "canceled")

    def on_power(self, _switch, on):
        if self.syncing:
            return False
        s = self.read()
        if not s.device:
            return True

        def done(_r, err):
            if err:
                msg = err.message
                self.fail("Wi-Fi is blocked (airplane mode?)" if "rfkill" in msg.lower() or
                          remote_error(err).endswith("NotAvailable") else f"Couldn't switch Wi-Fi: {msg}")
            self.refresh()
        if on and not s.adapter_on:
            self.iwd.set(s.adapter, ADAPTER, "Powered", GLib.Variant("b", True),
                         lambda r, e: done(r, e) if e else
                         self.iwd.set(s.device, DEVICE, "Powered", GLib.Variant("b", True), done))
        else:
            self.iwd.set(s.device, DEVICE, "Powered", GLib.Variant("b", on), done)
        if not on:
            self.signals = {}
        return True  # the switch follows iwd, not the click

    def on_auto(self, _switch, on):
        if self.syncing or not self.detail_known():
            return False
        self.iwd.set(self.detail_known(), KNOWN, "AutoConnect", GLib.Variant("b", on),
                     lambda _r, e: self.fail(f"Couldn't change Auto-Join: {e.message}") if e else self.refresh())
        return True

    def detail_known(self) -> str | None:
        """The known-network path behind the details page (it may show a Network)."""
        if self.iwd.get(self.detail, KNOWN):
            return self.detail
        return prop(self.iwd.get(self.detail, NETWORK), "KnownNetwork")

    def detail_network(self) -> str | None:
        if self.iwd.get(self.detail, NETWORK):
            return self.detail
        return next((n.path for n in self.read().networks if n.known == self.detail), None)

    def on_detail_join(self):
        path = self.detail_network()
        if path:
            self.go("main")
            self.join(path)

    def on_disconnect(self):
        s = self.read()
        self.iwd.call(s.device, STATION, "Disconnect", None,
                      lambda _r, e: self.fail(f"Couldn't disconnect: {e.message}") if e else self.refresh())
        self.go("main")

    def on_forget(self):
        """Asks first, under the row: a heading and the choice again (shared/menu.py)."""
        row = self.d["forget"].widget
        menu.under(row, lambda: [("Forget", self.forget_now, "danger")], heading="Forget this network?", held=row)

    def forget_now(self):
        known = self.detail_known()
        if known:
            self.iwd.call(known, KNOWN, "Forget", None,
                          lambda _r, e: self.fail(f"Couldn't forget it: {e.message}") if e else self.refresh())
        self.back()

    def on_join_hidden(self):
        name = self.hidden_name.get_text().strip()
        s = self.read()
        if not name or self.hidden or not s.device:
            return
        self.hidden = (name, self.hidden_pass.get_text())
        self.hidden_msg.remove_css_class("error")
        self.hidden_msg.set_label(f"Looking for “{name}”…")
        self.refresh()

        def done(_r, err):
            self.hidden = None
            if err is None:
                self.hidden_name.set_text("")
                self.hidden_pass.set_text("")
                self.hidden_msg.set_label("")
                if self.pages.current == "other":
                    self.go("main")
                return
            why = remote_error(err).rpartition(".")[2]
            self.hidden_msg.add_css_class("error")
            if "needs a password" not in self.hidden_msg.get_label():
                self.hidden_msg.set_label({
                    "NotFound": f"No hidden network called “{name}” in range.",
                    "NotHidden": f"“{name}” isn't hidden: pick it from the list.",
                    "ServiceSetOverlap": f"“{name}” isn't hidden: pick it from the list.",
                    "InvalidFormat": "Passwords are 8 to 63 characters.",
                    "Failed": "Couldn't join. Check the name and password.",
                }.get(why, f"Couldn't join: {err.message}"))
            self.refresh()
        self.iwd.call(s.device, STATION, "ConnectHiddenNetwork", GLib.Variant("(s)", (name,)), done,
                      timeout=JOIN_TIMEOUT)

    def on_wps(self):
        s = self.read()
        if not s.device:
            return
        if self.wps:
            self.iwd.call(s.device, WPS, "Cancel", None, lambda _r, _e: None)
            return
        self.wps = True
        self.errors.pop("wps", None)
        self.refresh()

        def done(_r, err):
            self.wps = False
            if err is None:
                self.go("main")
            elif not remote_error(err).endswith("Aborted"):
                timeout = remote_error(err).endswith(("Timeout", "NotFound", "Failed"))
                # on its row too: the main page's line can't be seen from the page it was asked on
                self.errors["wps"] = ("No router answered in time" if timeout else f"WPS: {err.message}",
                                      time.monotonic() + ERROR_FOR)
                self.fail("WPS didn't work: no router answered in time" if timeout else f"WPS: {err.message}")
            self.refresh()
        self.iwd.call(s.device, WPS, "PushButton", None, done, timeout=WPS_TIMEOUT)

    def on_sign_in(self):
        launch("xdg-open", SIGN_IN_URL, app=True)
        self.portal_for = None  # check again next time it opens
        self.hide()
