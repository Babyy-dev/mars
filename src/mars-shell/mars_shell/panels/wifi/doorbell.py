"""The hotspot's doorbell: a notification, with Allow and Block, for each device waiting to
join (state.json's "pending": it joined with the main password while "approve" is on),
taken down once it isn't waiting any more. The bar's Network source keeps one, since it
watches state.json all the time: so it rings with the Wi-Fi panel closed. No GTK."""

import sys

from gi.repository import Gio, GLib

from . import hotspot

NAME = "org.freedesktop.Notifications"
PATH = "/org/freedesktop/Notifications"
ICON = "network-wireless-hotspot-symbolic"
DISMISSED = -1  # rung, and put away by hand: not again while it waits


def log(msg: str) -> None:
    print(f"mars-shell: hotspot doorbell: {msg}", file=sys.stderr, flush=True)


class Doorbell:
    def __init__(self):
        self.rung: dict[str, int] = {}   # MAC -> its notification's id (0 until Notify answers)
        self.names: dict[str, str] = {}  # MAC -> the name it was rung with
        self.bus = None
        try:
            self.bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
            for signal, fn in (("ActionInvoked", self.on_action), ("NotificationClosed", self.on_closed)):
                self.bus.signal_subscribe(None, NAME, signal, PATH, None, Gio.DBusSignalFlags.NONE, fn)
        except GLib.Error as e:
            log(e.message)

    def ring(self, pending: list) -> None:
        """state.json's pending list, each time it's read."""
        now = {w["mac"]: str(w.get("name") or "") for w in pending
               if isinstance(w, dict) and isinstance(w.get("mac"), str)}
        for mac in [m for m in self.rung if m not in now]:
            self.put_away(mac)
        for mac, name in now.items():
            if mac not in self.rung or (self.rung[mac] != DISMISSED and name != self.names.get(mac)):
                self.notify(mac, name)  # new, or its name came (DHCP's later): the same one, renamed

    def notify(self, mac: str, name: str) -> None:
        if not self.bus:
            return
        self.rung.setdefault(mac, 0)
        self.names[mac] = name
        hints = {"urgency": GLib.Variant("y", 1), "category": GLib.Variant("s", "network"),
                 "x-canonical-private-synchronous": GLib.Variant("s", f"mars-hotspot-{mac}")}
        params = GLib.Variant("(susssasa{sv}i)", (
            "Personal Hotspot", 0, ICON, f"{name or 'A device'} wants to join", mac.upper(),
            ["allow", "Allow", "block", "Block"], hints, 0))

        def done(bus, result):
            try:
                note_id = bus.call_finish(result).unpack()[0]
            except GLib.Error as e:
                log(e.message)
                return
            if mac in self.rung and self.rung[mac] != DISMISSED:
                self.rung[mac] = note_id
            else:  # stopped waiting while Notify was out
                self.close(note_id)
        self.bus.call(NAME, PATH, NAME, "Notify", params, GLib.VariantType("(u)"),
                      Gio.DBusCallFlags.NONE, -1, None, done)

    def put_away(self, mac: str) -> None:
        note_id = self.rung.pop(mac, 0)
        self.names.pop(mac, None)
        if note_id > 0:
            self.close(note_id)

    def close(self, note_id: int) -> None:
        self.bus.call(NAME, PATH, NAME, "CloseNotification", GLib.Variant("(u)", (note_id,)), None,
                      Gio.DBusCallFlags.NONE, -1, None, None)

    def mac_of(self, note_id: int) -> str | None:
        return next((m for m, i in self.rung.items() if i == note_id and i > 0), None)

    def on_action(self, _bus, _sender, _path, _iface, _signal, params):
        note_id, key = params.unpack()
        mac = self.mac_of(note_id)
        if not mac:
            return
        if key == "allow":
            hotspot.allow(mac)
        elif key == "block":
            hotspot.block(mac)

    def on_closed(self, _bus, _sender, _path, _iface, _signal, params):
        mac = self.mac_of(params.unpack()[0])
        if mac:
            self.rung[mac] = DISMISSED
