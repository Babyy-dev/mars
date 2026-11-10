"""The org.freedesktop.Notifications server on the session bus (spec 1.2). No GTK: it
parses calls into Notes and hands them to the panel, and sends the signals back."""

import sys

from gi.repository import Gio, GLib

from .model import parse

NAME = "org.freedesktop.Notifications"
PATH = "/org/freedesktop/Notifications"
XML = f"""
<node><interface name="{NAME}">
  <method name="GetCapabilities"><arg direction="out" type="as"/></method>
  <method name="Notify">
    <arg direction="in" type="s"/><arg direction="in" type="u"/><arg direction="in" type="s"/>
    <arg direction="in" type="s"/><arg direction="in" type="s"/><arg direction="in" type="as"/>
    <arg direction="in" type="a{{sv}}"/><arg direction="in" type="i"/>
    <arg direction="out" type="u"/>
  </method>
  <method name="CloseNotification"><arg direction="in" type="u"/></method>
  <method name="GetServerInformation">
    <arg direction="out" type="s"/><arg direction="out" type="s"/>
    <arg direction="out" type="s"/><arg direction="out" type="s"/>
  </method>
  <signal name="NotificationClosed"><arg type="u"/><arg type="u"/></signal>
  <signal name="ActionInvoked"><arg type="u"/><arg type="s"/></signal>
  <signal name="ActivationToken"><arg type="u"/><arg type="s"/></signal>
</interface></node>
"""
CAPABILITIES = ["actions", "body", "body-markup", "body-hyperlinks", "icon-static", "persistence"]

# NotificationClosed reasons
EXPIRED, DISMISSED, CLOSED = 1, 2, 3


def log(msg: str) -> None:
    print(f"mars-shell: notifications: {msg}", file=sys.stderr, flush=True)


class Server:
    """on_notify(note, replaced: bool) and on_close(id) are the panel's."""

    def __init__(self, on_notify, on_close):
        self.on_notify, self.on_close = on_notify, on_close
        self.conn = None
        self.next_id = 1
        self.live: set[int] = set()  # ids the apps may still refer to
        self.sync: dict[str, int] = {}  # x-canonical-private-synchronous key -> its id
        self.owner = None

    def start(self) -> None:
        self.owner = Gio.bus_own_name(
            Gio.BusType.SESSION, NAME,
            Gio.BusNameOwnerFlags.REPLACE | Gio.BusNameOwnerFlags.ALLOW_REPLACEMENT,
            self.on_bus, lambda *_: log("serving"), lambda *_: log("lost the bus name to another server"))

    def on_bus(self, conn, _name):
        self.conn = conn
        info = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]
        conn.register_object(PATH, info, self.on_call, None, None)

    def on_call(self, _conn, _sender, _path, _iface, method, params, invocation):
        try:
            if method == "Notify":
                replaces = params.get_child_value(1).get_uint32()
                key = self.sync_key(params)
                if replaces not in self.live and key and self.sync.get(key) in self.live:
                    replaces = self.sync[key]  # same key: one notification, updated in place
                note_id = replaces if replaces in self.live else self.take_id()
                if key:
                    self.sync[key] = note_id
                note = parse(note_id, params)
                self.live.add(note_id)
                invocation.return_value(GLib.Variant("(u)", (note_id,)))
                self.on_notify(note, note_id == replaces)
            elif method == "CloseNotification":
                note_id = params.unpack()[0]
                invocation.return_value(None)
                if note_id in self.live:
                    self.on_close(note_id)
                    self.closed(note_id, CLOSED)
            elif method == "GetCapabilities":
                invocation.return_value(GLib.Variant("(as)", (CAPABILITIES,)))
            elif method == "GetServerInformation":
                invocation.return_value(GLib.Variant("(ssss)", ("mars-shell", "marsian", "1", "1.2")))
            else:
                invocation.return_dbus_error("org.freedesktop.DBus.Error.UnknownMethod", method)
        except Exception as e:  # a malformed call mustn't take the host down
            log(f"{method}: {e!r}")
            invocation.return_dbus_error("org.freedesktop.DBus.Error.Failed", str(e))

    @staticmethod
    def sync_key(params: GLib.Variant) -> str | None:
        """The x-canonical-private-synchronous (or "synchronous") hint: notifications
        sharing one replace each other (a status that changes: VPN reconnecting -> back)."""
        hints = params.get_child_value(6)
        for name in ("x-canonical-private-synchronous", "synchronous", "x-dunst-stack-tag"):
            v = hints.lookup_value(name, None)
            if v is not None and v.get_type_string() == "s" and v.get_string():
                return f"{name}:{v.get_string()}"
        return None

    def take_id(self) -> int:
        note_id = self.next_id
        self.next_id = self.next_id % 0xFFFFFFFF + 1
        return note_id

    def emit(self, signal: str, fmt: str, *args) -> None:
        if self.conn:
            self.conn.emit_signal(None, PATH, NAME, signal, GLib.Variant(fmt, args))

    def closed(self, note_id: int, reason: int) -> None:
        """Tell the app its notification is gone (and forget its id)."""
        if note_id in self.live:
            self.live.discard(note_id)
            for key in [k for k, v in self.sync.items() if v == note_id]:
                del self.sync[key]
            self.emit("NotificationClosed", "(uu)", note_id, reason)

    def invoke(self, note_id: int, key: str, token: str | None = None) -> None:
        if token:  # xdg-activation: lets the app raise its window on Wayland
            self.emit("ActivationToken", "(us)", note_id, token)
        self.emit("ActionInvoked", "(us)", note_id, key)
