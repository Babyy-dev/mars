"""BlueZ over D-Bus (org.bluez on the system bus), and what its values mean. Gio only:
no GTK."""

import sys

from gi.repository import Gio, GLib

BLUEZ = "org.bluez"
ADAPTER, DEVICE, BATTERY = f"{BLUEZ}.Adapter1", f"{BLUEZ}.Device1", f"{BLUEZ}.Battery1"
AGENT_MANAGER = f"{BLUEZ}.AgentManager1"
AGENT_PATH = "/dev/marsian/shell/bluetooth_agent"
AGENT_XML = f"""<node><interface name="{BLUEZ}.Agent1">
  <method name="Release"/>
  <method name="RequestPinCode"><arg type="o" direction="in"/><arg type="s" direction="out"/></method>
  <method name="DisplayPinCode"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
  <method name="RequestPasskey"><arg type="o" direction="in"/><arg type="u" direction="out"/></method>
  <method name="DisplayPasskey"><arg type="o" direction="in"/><arg type="u" direction="in"/>
    <arg type="q" direction="in"/></method>
  <method name="RequestConfirmation"><arg type="o" direction="in"/><arg type="u" direction="in"/></method>
  <method name="RequestAuthorization"><arg type="o" direction="in"/></method>
  <method name="AuthorizeService"><arg type="o" direction="in"/><arg type="s" direction="in"/></method>
  <method name="Cancel"/>
</interface></node>"""
REJECTED, CANCELED = f"{BLUEZ}.Error.Rejected", f"{BLUEZ}.Error.Canceled"

ERROR_FOR = 8             # s an error stays up in its row
CONNECT_TIMEOUT = 60_000  # ms: Connect returns once every profile is up (or failed)
PAIR_TIMEOUT = 150_000    # ms: Pair waits for the code to be confirmed or typed

# Device1.Icon (freedesktop icon names) -> what it is
KINDS = {
    "audio-headphones": "Headphones", "audio-headset": "Headset", "audio-card": "Speaker",
    "phone": "Phone", "modem": "Modem", "computer": "Computer", "input-keyboard": "Keyboard",
    "input-mouse": "Mouse", "input-tablet": "Tablet", "input-gaming": "Game Controller",
    "printer": "Printer", "camera-photo": "Camera", "camera-video": "Camera",
    "video-display": "Display", "network-wireless": "Network", "multimedia-player": "Media Player",
}


def log(msg: str) -> None:
    print(f"mars-bluetooth: {msg}", file=sys.stderr, flush=True)


def prop(proxy, name: str, default=None):
    if proxy is None:
        return default
    value = proxy.get_cached_property(name)
    return default if value is None else value.unpack()


def error_name(e: GLib.Error | None) -> str:
    """org.bluez.Error.Failed -> Failed ('' for a local error)."""
    if e is None:
        return ""
    return (Gio.DBusError.get_remote_error(e) or "").rpartition(".")[2]


def error_text(e: GLib.Error) -> str:
    """The message BlueZ put in it, without GDBus's 'GDBus.Error:name: ' prefix."""
    Gio.DBusError.strip_remote_error(e)
    return e.message


def kind(icon: str | None) -> str:
    return KINDS.get(icon or "", "Bluetooth Device")


class Bluez:
    """BlueZ's objects through a D-Bus object manager, which keeps their properties
    current. on_change() runs (once per main-loop turn) after anything changes.

    The agent (org.bluez.Agent1) is exported and registered only while a pairing this
    panel started runs: register_agent() before Pair, unregister_agent() after."""

    def __init__(self, on_change):
        self.on_change = on_change
        self.manager = None
        self.failed = False      # no system bus at all
        self.queued = False
        self.agent_id = 0        # the exported object, while there is one
        self.agent_wanted = False
        Gio.DBusObjectManagerClient.new_for_bus(
            Gio.BusType.SYSTEM, Gio.DBusObjectManagerClientFlags.DO_NOT_AUTO_START, BLUEZ, "/",
            None, None, None, self.ready, None)

    def ready(self, _src, result, _data):
        try:
            self.manager = Gio.DBusObjectManagerClient.new_for_bus_finish(result)
        except GLib.Error as e:
            log(f"no system bus: {e.message}")
            self.failed = True
            self.changed()
            return
        for signal in ("object-added", "object-removed", "interface-added", "interface-removed",
                       "interface-proxy-properties-changed", "notify::name-owner"):
            self.manager.connect(signal, lambda *_: self.changed())
        self.changed()

    def changed(self):
        if not self.queued:
            self.queued = True
            GLib.idle_add(self.flush)

    def flush(self):
        self.queued = False
        self.on_change()
        return GLib.SOURCE_REMOVE

    # ── reading ──

    def loading(self) -> bool:
        return self.manager is None and not self.failed

    def running(self) -> bool:
        return bool(self.manager and self.manager.get_name_owner())

    def objects(self, iface: str) -> list:
        """[(path, proxy)] of every object with iface, by path (a stable order)."""
        if not self.running():
            return []
        out = []
        for obj in self.manager.get_objects():
            proxy = obj.get_interface(iface)
            if proxy is not None:
                out.append((obj.get_object_path(), proxy))
        return sorted(out, key=lambda o: o[0])

    def get(self, path: str | None, iface: str):
        if not path or not self.running():
            return None
        return self.manager.get_interface(path, iface)

    # ── doing ──

    def call(self, path, iface, method, args=None, done=None, timeout=25_000):
        """An async method call; done(result, error) on the main loop."""
        if not self.running():
            if done:
                done(None, GLib.Error("bluetoothd isn't running"))
            return

        def finished(conn, result, _data):
            try:
                value, err = conn.call_finish(result).unpack(), None
            except GLib.Error as e:
                value, err = None, e
            if done:
                done(value, err)
        self.manager.get_connection().call(BLUEZ, path, iface, method, args, None,
                                           Gio.DBusCallFlags.NO_AUTO_START, timeout, None, finished, None)

    def set(self, path, iface, name, value: GLib.Variant, done=None):
        self.call(path, "org.freedesktop.DBus.Properties", "Set",
                  GLib.Variant("(ssv)", (iface, name, value)), done)

    # ── the agent ──

    def register_agent(self, on_call, done) -> None:
        """Export the agent and register it with BlueZ; done(error or None). on_call(method,
        args, invocation) gets BlueZ's requests, and must answer each invocation."""
        self.agent_wanted = True
        if not self.running():
            done(GLib.Error("bluetoothd isn't running"))
            return
        if not self.agent_id:
            info = Gio.DBusNodeInfo.new_for_xml(AGENT_XML).interfaces[0]

            def method(_conn, sender, _path, _iface, name, params, invocation):
                if sender != self.manager.get_name_owner():  # only bluetoothd may ask
                    invocation.return_dbus_error(REJECTED, "not bluetoothd")
                    return
                on_call(name, params.unpack(), invocation)
            self.agent_id = self.manager.get_connection().register_object_with_closures2(
                AGENT_PATH, info, method, None, None)

        def registered(_r, err):
            done(None if err is None or error_name(err) == "AlreadyExists" else err)
        self.call("/org/bluez", AGENT_MANAGER, "RegisterAgent",
                  GLib.Variant("(os)", (AGENT_PATH, "KeyboardDisplay")), registered)

    def unregister_agent(self) -> None:
        """Unregister it, then take the object off the bus (unless a new pairing wants it
        again by then)."""
        if not self.agent_wanted:
            return
        self.agent_wanted = False

        def unexport(*_):
            if self.agent_id and not self.agent_wanted and self.manager:
                self.manager.get_connection().unregister_object(self.agent_id)
                self.agent_id = 0
        if self.running():
            self.call("/org/bluez", AGENT_MANAGER, "UnregisterAgent", GLib.Variant("(o)", (AGENT_PATH,)),
                      unexport)
        else:
            unexport()
