"""iwd over D-Bus (net.connman.iwd), and how its numbers read. Gio only: no GTK."""

import json
import subprocess
import sys
import urllib.request
from datetime import datetime, timezone

from gi.repository import Gio, GLib

IWD = "net.connman.iwd"
DEVICE, ADAPTER, STATION = f"{IWD}.Device", f"{IWD}.Adapter", f"{IWD}.Station"
NETWORK, KNOWN, DIAG, WPS = f"{IWD}.Network", f"{IWD}.KnownNetwork", f"{IWD}.StationDiagnostic", \
    f"{IWD}.SimpleConfiguration"
AGENT_PATH = "/dev/marsian/shell/wifi_agent"
AGENT_XML = f"""<node><interface name="{IWD}.Agent">
  <method name="Release"/>
  <method name="RequestPassphrase"><arg type="o" direction="in"/><arg type="s" direction="out"/></method>
  <method name="RequestPrivateKeyPassphrase"><arg type="o" direction="in"/><arg type="s" direction="out"/></method>
  <method name="RequestUserNameAndPassword"><arg type="o" direction="in"/>
    <arg type="s" direction="out"/><arg type="s" direction="out"/></method>
  <method name="RequestUserPassword"><arg type="o" direction="in"/><arg type="s" direction="in"/>
    <arg type="s" direction="out"/></method>
  <method name="Cancel"><arg type="s" direction="in"/></method>
</interface></node>"""
CANCELED = f"{IWD}.Agent.Error.Canceled"

ERROR_FOR = 8           # s an error stays up
JOIN_TIMEOUT = 180_000  # ms: Connect returns only once joined (or failed), password typing included
WPS_TIMEOUT = 130_000   # ms: iwd gives push-button two minutes
PORTAL_URL = "http://nmcheck.gnome.org/check_network_status.txt"
PORTAL_OK = "NetworkManager is online"
PORTAL_TTL = 300        # s a sign-in check holds (a portal can start asking again while joined)
SIGN_IN_URL = "http://neverssl.com"  # plain http, so a captive portal can catch it
OFFLINE = ("off", "loading", "noiwd", "nodevice")  # states with no station to talk to


def log(msg: str) -> None:
    print(f"mars-wifi: {msg}", file=sys.stderr, flush=True)


def prop(proxy, name: str, default=None):
    if proxy is None:
        return default
    value = proxy.get_cached_property(name)
    return default if value is None else value.unpack()


def remote_error(e: GLib.Error) -> str:
    return Gio.DBusError.get_remote_error(e) or ""


def bars(dbm: float | None) -> int:
    if dbm is None:
        return 0
    for i, floor in enumerate((-60, -67, -74, -81)):
        if dbm >= floor:
            return 4 - i
    return 0


def quality(dbm: float) -> str:
    return ("Weak", "Weak", "Fair", "Good", "Excellent")[bars(dbm)]


def band(mhz: int) -> str:
    return "2.4 GHz" if mhz < 3000 else "5 GHz" if mhz < 5925 else "6 GHz"


def rate(units: int | None) -> str:
    """iwd's bitrates come in 100 kbit/s."""
    if not units:
        return "—"
    mbps = units / 10
    return f"{mbps / 1000:.1f} Gb/s" if mbps >= 1000 else f"{mbps:.0f} Mb/s"


def duration(s: int) -> str:
    if s < 60:
        return f"{s} s"
    if s < 3600:
        return f"{s // 60} min"
    if s < 86400:
        return f"{s // 3600} h {s // 60 % 60} min"
    return f"{s // 86400} d {s // 3600 % 24} h"


def ago(iso: str | None) -> str:
    if not iso:
        return "Never joined"
    try:
        then = datetime.fromisoformat(iso.replace("Z", "+00:00"))
    except ValueError:
        return ""
    s = int((datetime.now(timezone.utc) - then).total_seconds())
    if s < 120:
        return "Joined just now"
    if s < 3600:
        return f"Joined {s // 60} min ago"
    if s < 86400:
        return f"Joined {s // 3600} h ago"
    days = s // 86400
    return f"Joined {days} day{'s' if days != 1 else ''} ago" if days < 60 else f"Joined {then:%b %Y}"


def security(kind: str) -> str:
    return {"open": "None", "psk": "WPA Personal", "8021x": "Enterprise", "wep": "WEP",
            "hotspot": "Passpoint"}.get(kind, kind)


def addresses(ifname: str) -> dict:
    """IPs, router and DNS of the Wi-Fi link (subprocesses: call off the main loop)."""
    out = {"ip4": None, "ip6": None, "router": None, "dns": None}

    def run(*cmd):
        try:
            return subprocess.run(cmd, capture_output=True, text=True, timeout=3).stdout
        except (OSError, subprocess.SubprocessError):
            return ""
    try:
        for link in json.loads(run("ip", "-j", "addr", "show", "dev", ifname) or "[]"):
            for a in link.get("addr_info", []):
                if a.get("family") == "inet" and not out["ip4"]:
                    out["ip4"] = a.get("local")
                elif a.get("family") == "inet6" and a.get("scope") == "global" and not out["ip6"]:
                    out["ip6"] = a.get("local")
        routes = json.loads(run("ip", "-j", "route", "show", "default", "dev", ifname) or "[]")
        out["router"] = next((r.get("gateway") for r in routes if r.get("gateway")), None)
    except ValueError:
        pass
    servers = run("resolvectl", "dns", ifname).partition(":")[2].split()
    out["dns"] = ", ".join(servers[:2]) or None
    return out


def captive() -> bool | None:
    """True behind a sign-in page, False online, None if it couldn't tell (offline)."""
    try:
        with urllib.request.urlopen(PORTAL_URL, timeout=5) as r:
            return r.read(200).decode(errors="replace").strip() != PORTAL_OK
    except (OSError, ValueError):
        return None


class Iwd:
    """iwd's objects through a D-Bus object manager, which keeps their properties current:
    the bar's (one client per process) when it has one, else its own. on_change() runs
    (once per main-loop turn) after anything changes, but only between listen() and
    ignore(): a closed panel hears nothing. on_agent() gets the agent's method calls."""

    def __init__(self, on_change, on_agent, manager=None):
        self.on_change, self.on_agent = on_change, on_agent
        self.manager = manager
        self.agent_id = 0
        self.agent_with = None   # iwd's bus name the agent is registered with (a restart forgets us)
        self.handlers = []       # signal handlers on the manager, while listening
        self.listening = False
        self.queued = False
        if manager is None:
            Gio.DBusObjectManagerClient.new_for_bus(
                Gio.BusType.SYSTEM, Gio.DBusObjectManagerClientFlags.NONE, IWD, "/",
                None, None, None, self.ready, None)

    def ready(self, _src, result, _data):
        try:
            self.manager = Gio.DBusObjectManagerClient.new_for_bus_finish(result)
        except GLib.Error as e:
            log(f"no system bus: {e.message}")
            return
        if self.listening:
            self.listen()

    def listen(self):
        """Follow iwd (on_change) from now until ignore()."""
        self.listening = True
        if self.manager is None or self.handlers:
            return
        for signal in ("object-added", "object-removed", "interface-added", "interface-removed",
                       "interface-proxy-properties-changed"):
            self.handlers.append(self.manager.connect(signal, self.changed))
        self.handlers.append(self.manager.connect("notify::name-owner", self.owner_changed))
        self.owner_changed()

    def ignore(self):
        self.listening = False
        for handler in self.handlers:
            self.manager.disconnect(handler)
        self.handlers.clear()

    def owner_changed(self, *_):
        owner = self.manager.get_name_owner()
        if owner and owner != self.agent_with:
            self.register_agent(owner)
        self.changed()

    def register_agent(self, owner: str):
        conn = self.manager.get_connection()
        if not self.agent_id:
            info = Gio.DBusNodeInfo.new_for_xml(AGENT_XML).interfaces[0]

            def method(_conn, _sender, _path, _iface, name, params, invocation):
                self.on_agent(name, params.unpack(), invocation)
            self.agent_id = conn.register_object_with_closures2(AGENT_PATH, info, method, None, None)
        self.agent_with = owner

        def done(_r, e):
            if e and remote_error(e) != f"{IWD}.AlreadyExists":
                self.agent_with = None
                log(f"agent: {e.message}")
        self.call("/net/connman/iwd", f"{IWD}.AgentManager", "RegisterAgent",
                  GLib.Variant("(o)", (AGENT_PATH,)), done)

    def changed(self, *_):
        if not self.queued:
            self.queued = True
            GLib.idle_add(self.flush)

    def flush(self):
        self.queued = False
        self.on_change()
        return GLib.SOURCE_REMOVE

    def running(self) -> bool:
        return bool(self.manager and self.manager.get_name_owner())

    def objects(self, iface: str) -> list:
        if not self.running():
            return []
        out = []
        for obj in self.manager.get_objects():
            proxy = obj.get_interface(iface)
            if proxy is not None:
                out.append((obj.get_object_path(), proxy))
        return out

    def get(self, path: str | None, iface: str):
        if not path or not self.running():
            return None
        return self.manager.get_interface(path, iface)

    def call(self, path, iface, method, args=None, done=None, timeout=25_000):
        """An async method call; done(result, error) on the main loop."""
        if self.manager is None:
            if done:
                done(None, GLib.Error("iwd isn't running"))
            return

        def finished(conn, result, _data):
            try:
                value, err = conn.call_finish(result).unpack(), None
            except GLib.Error as e:
                value, err = None, e
            if done:
                done(value, err)
        self.manager.get_connection().call(IWD, path, iface, method, args, None,
                                           Gio.DBusCallFlags.NONE, timeout, None, finished, None)

    def set(self, path, iface, name, value: GLib.Variant, done=None):
        self.call(path, "org.freedesktop.DBus.Properties", "Set",
                  GLib.Variant("(ssv)", (iface, name, value)), done)
