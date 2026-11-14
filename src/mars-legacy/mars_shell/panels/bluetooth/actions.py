"""What the Bluetooth panel's clicks do, and its answers to BlueZ's agent calls."""

import time
from types import SimpleNamespace

from gi.repository import GLib

from mars_shell.shared import menu

from .bluez import (ADAPTER, CANCELED, CONNECT_TIMEOUT, DEVICE, ERROR_FOR, PAIR_TIMEOUT, REJECTED, error_name,
                    error_text, log, prop)

# Pair's errors -> what the row says (None: say nothing, it was called off here)
PAIR_ERRORS = {
    "AuthenticationCanceled": None, "AuthenticationFailed": "Pairing failed. Was the code right?",
    "AuthenticationRejected": "It turned the pairing down", "AuthenticationTimeout": "It didn't answer in time",
    "ConnectionAttemptFailed": "Couldn't reach it. Is it in pairing mode?",
}


def connect_error(err) -> str | None:
    """Connect's error -> what the row says (None: nothing went wrong after all)."""
    name, text = error_name(err), error_text(err)
    if name in ("AlreadyConnected", "InProgress"):
        return None
    if any(why in text for why in ("page-timeout", "Host is down", "abort-by-local", "le-connection-abort")):
        return "Not in range, or switched off"
    if "profile-unavailable" in text:
        return "Nothing on this computer can use it"
    if name == "NotReady":
        return "Bluetooth is still starting"
    return "Couldn't connect"


class Actions:
    """Part of BluetoothPanel (panel.py): connecting, pairing and the agent that pairing
    needs, Forget, and the power switch."""

    def fail(self, msg: str, path: str | None = None):
        until = time.monotonic() + ERROR_FOR
        if path:
            self.errors[path] = (msg, until)
        else:
            self.error = (msg, until)
        self.listed = None
        self.refresh()

    def settle(self, path: str):
        """Its pending action is over (it worked, or fail() said why)."""
        self.busy.pop(path, None)
        self.listed = None
        self.refresh()

    # ── a device's row ──

    def activate(self, path: str):
        """A click on a row: connect or disconnect a paired device, pair a new one."""
        d = next((d for d in self.read().devices if d.path == path), None)
        if d is None or path in self.busy:
            return
        if not d.paired:
            self.pair(path)
        elif d.connected:
            self.disconnect(path)
        else:
            self.connect(path)

    def connect(self, path: str):
        self.busy[path] = "connecting"
        self.errors.pop(path, None)
        self.listed = None
        self.refresh()

        def done(_r, err):
            if err is not None and (why := connect_error(err)):
                self.errors[path] = (why, time.monotonic() + ERROR_FOR)
                log(f"connect {path}: {error_text(err)}")
            self.settle(path)
        self.bluez.call(path, DEVICE, "Connect", None, done, timeout=CONNECT_TIMEOUT)

    def disconnect(self, path: str):
        self.busy[path] = "disconnecting"
        self.errors.pop(path, None)
        self.listed = None
        self.refresh()

        def done(_r, err):
            if err is not None and error_name(err) != "NotConnected":
                self.errors[path] = ("Couldn't disconnect", time.monotonic() + ERROR_FOR)
                log(f"disconnect {path}: {error_text(err)}")
            self.settle(path)
        self.bluez.call(path, DEVICE, "Disconnect", None, done)

    # ── the details page ──

    def open_details(self, path: str):
        self.detail = path
        self.go("details")

    def on_detail_connect(self):
        d = next((d for d in self.read().devices if d.path == self.detail), None)
        if d is None or d.path in self.busy:
            return
        (self.disconnect if d.connected else self.connect)(d.path)

    def on_forget(self):
        """Asks first, under the row: a heading and the choice again (shared/menu.py)."""
        row = self.d["forget"].widget
        menu.under(row, lambda: [("Forget", self.forget_now, "danger")], heading="Forget this device?", held=row)

    def forget_now(self):
        path = self.detail
        adapter = prop(self.bluez.get(path, DEVICE), "Adapter")
        if adapter:
            self.bluez.call(adapter, ADAPTER, "RemoveDevice", GLib.Variant("(o)", (path,)),
                            lambda _r, e: self.fail(f"Couldn't forget it: {error_text(e)}") if e else self.refresh())
        self.back()

    # ── the switch ──

    def on_power(self, _switch, on):
        if self.syncing:
            return False
        s = self.read()
        if not s.adapter:
            return True

        def done(_r, err):
            if err:
                text = error_text(err)
                self.fail("Bluetooth is blocked (airplane mode?)" if error_name(err) == "Blocked"
                          or "rfkill" in text.lower() else f"Couldn't switch Bluetooth: {text}")
            self.refresh()
        self.bluez.set(s.adapter, ADAPTER, "Powered", GLib.Variant("b", on), done)
        return True  # the switch follows BlueZ, not the click

    # ── pairing, and the agent it needs ──

    def pair(self, path: str):
        """Pair (as BlueZ's agent for just this), trust it so it can come back by itself,
        then connect. One at a time."""
        if self.pairing:
            return
        self.pairing, self.called_off = path, False
        self.busy[path] = "pairing"
        self.errors.pop(path, None)
        self.listed = None
        self.refresh()

        def registered(err):
            if self.called_off:  # before Pair went out: there's nothing for BlueZ to cancel
                self.paired(path, None, canceled=True)
                return
            if err is not None:
                self.paired(path, err)
                return
            self.bluez.call(path, DEVICE, "Pair", None, lambda _r, e: self.paired(path, e), timeout=PAIR_TIMEOUT)
        self.bluez.register_agent(self.on_agent, registered)

    def paired(self, path: str, err, canceled: bool = False):
        """Pair is over: as BlueZ's agent we're done; on to trusting and connecting."""
        self.bluez.unregister_agent()
        self.pairing = None
        self.prompt = None
        if canceled or (err is not None and error_name(err) != "AlreadyExists"):
            why = None if canceled else PAIR_ERRORS.get(error_name(err), "Couldn't pair")
            if err is not None:
                log(f"pair {path}: {error_text(err)}")
            if why:
                self.errors[path] = (why, time.monotonic() + ERROR_FOR)
            self.settle(path)
            return
        self.busy.pop(path, None)
        self.bluez.set(path, DEVICE, "Trusted", GLib.Variant("b", True),
                       lambda _r, e: e and log(f"trust {path}: {error_text(e)}"))
        self.connect(path)

    def on_agent(self, method, args, invocation):
        device = args[0] if args else None
        if method == "Release":
            invocation.return_value(None)
            return
        if method == "Cancel":  # BlueZ took its question back
            invocation.return_value(None)
            if self.prompt:
                self.prompt = None
                self.listed = None
                self.refresh()
            return
        if device != self.pairing:  # only for the pairing started here
            invocation.return_dbus_error(REJECTED, "not a pairing started here")
            return
        if method in ("RequestAuthorization", "AuthorizeService"):
            invocation.return_value(None)  # the pairing the user just clicked for
            return
        if not self.shown:  # nobody to show a code to
            invocation.return_dbus_error(CANCELED, "the panel closed")
            return
        if method in ("DisplayPasskey", "DisplayPinCode"):
            invocation.return_value(None)  # shown, not answered: the device gets it typed in
            code = f"{args[1]:06d}" if method == "DisplayPasskey" else args[1]
            entered = args[2] if method == "DisplayPasskey" else 0
            self.ask_for(device, "passkey-shown" if method == "DisplayPasskey" else "pin-shown", code, entered)
        elif method == "RequestConfirmation":
            self.ask_for(device, "confirm", f"{args[1]:06d}", 0, invocation)
        elif method == "RequestPinCode":
            self.ask_for(device, "pin", "", 0, invocation)
        elif method == "RequestPasskey":
            self.ask_for(device, "passkey", "", 0, invocation)
        else:
            invocation.return_dbus_error(REJECTED, f"{method} isn't handled here")

    def ask_for(self, path, kind, code, entered, invocation=None):
        old = self.prompt
        if old and old.invocation and old.invocation is not invocation:
            old.invocation.return_dbus_error(CANCELED, "asked again")
        if not (old and old.path == path and old.kind == kind):
            self.ask_entry.set_text("")
        self.prompt = SimpleNamespace(path=path, kind=kind, code=code, entered=entered, invocation=invocation)
        if self.pages.current != "main":
            self.go("main")
        self.listed = None
        self.refresh()

    def answer_text(self):
        """The code typed so far, if it's one BlueZ would take (else None)."""
        text = self.ask_entry.get_text().strip()
        if not self.prompt or not text:
            return None
        if self.prompt.kind == "passkey":
            return int(text) if text.isdigit() and int(text) <= 999_999 else None
        return text

    def answer(self):
        p = self.prompt
        if not p or not p.invocation:
            return
        if p.kind == "confirm":
            p.invocation.return_value(None)
        else:
            value = self.answer_text()
            if value is None:
                return
            p.invocation.return_value(GLib.Variant("(u)" if p.kind == "passkey" else "(s)", (value,)))
        self.prompt = None
        self.ask_entry.set_text("")
        self.listed = None
        self.refresh()

    def cancel_pairing(self):
        """Call off the pairing started here (Cancel, Esc, or the panel closing)."""
        p, self.prompt = self.prompt, None
        if p and p.invocation:
            p.invocation.return_dbus_error(CANCELED, "canceled")
        path = self.pairing
        if path and not self.called_off:  # Pair then returns, canceled, and paired() tidies up
            self.called_off = True
            self.bluez.call(path, DEVICE, "CancelPairing", None, lambda _r, _e: None)
        self.listed = None
        self.refresh()

    # ── from the command line ──

    def on_command(self, args):
        """mars-shell send bluetooth connect|disconnect|pair|forget <name or address>: what
        a click on its row (or on Forget) does, for keybindings and scripts. A device that
        isn't paired is only known while something is discovering (the panel, open)."""
        if len(args) < 2 or args[0] not in ("connect", "disconnect", "pair", "forget"):
            log("send bluetooth connect|disconnect|pair|forget <name or address>")
            return
        self.ensure_built()
        verb, who = args[0], " ".join(args[1:]).lower()
        d = next((d for d in self.read().devices if who in (d.address.lower(), d.name.lower())), None)
        if d is None:
            log(f"no device {who!r}")
        elif d.path in self.busy:
            log(f"{d.name} is busy: {self.busy[d.path]}")
        elif verb == "forget":
            self.detail = d.path  # (asked for by name: no menu to answer)
            self.forget_now()
        elif verb == "pair":
            self.pair(d.path)
        elif verb == "connect" and not d.connected:
            self.connect(d.path)
        elif verb == "disconnect" and d.connected:
            self.disconnect(d.path)
