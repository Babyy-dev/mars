"""What the bar's icons show, each followed by events (no polling, no GTK): Wi-Fi from iwd,
Bluetooth from BlueZ, the VPN from its daemon's file, the battery from kernel uevents,
a screen recording from its pidfile. Each calls on_change() (coalesced, on the main loop)
when what it shows changes; the bar reads the attributes then.

Sound isn't here: the bar watches shared/audio.py, the host's one WirePlumber client."""

import json
import os
import select
import sys
import threading
import time
from pathlib import Path

from gi.repository import Gio, GLib

from mars_shell.panels.bluetooth.bluez import ADAPTER, DEVICE, Bluez, prop
from mars_shell.panels.power.system import (CRITICAL_AT, GLYPHS, GLYPHS_CHARGING, GLYPH_PLUGGED, MODES, PROFILE,
                                            SAVER_AT, battery_info, on_ac, power_event, power_events, read,
                                            uevents)
from mars_shell.panels.vpn.state import BAR as VPN_BAR
from mars_shell.panels.wifi.doorbell import Doorbell
from mars_shell.panels.wifi.hotspot import STATE as HOTSPOT_STATE



def log(msg: str) -> None:
    print(f"mars-shell: bar: {msg}", file=sys.stderr, flush=True)

IWD = "net.connman.iwd"
SIGNAL_PATH = "/dev/marsian/shell/bar_signal"
SIGNAL_XML = f"""<node><interface name="{IWD}.SignalLevelAgent">
  <method name="Release"><arg type="o" direction="in"/></method>
  <method name="Changed"><arg type="o" direction="in"/><arg type="y" direction="in"/></method>
</interface></node>"""
SIGNAL_FLOORS = (-60, -67, -74, -81)  # dBm: iwd says which band the signal is in (wifi/iwd.py's bars())
BATTERY_EVERY = 30  # s between battery reads without a power_supply uevent. Plug/unplug and
# status changes come as uevents; whether this firmware also notifies each 1% of capacity is
# unverified (the battery was held at its limit when checked), so the percentage creep still
# gets a fallback read, but a sparing one: each read can wake the embedded controller.
BATTERY_SETTLE = 5  # s: one more read this soon after a plug/unplug, once the firmware has
# caught up (its status and current lag the adapter by a few seconds, with no uevent of their own)
RECORDING_PID = Path("/tmp/wf-recorder.pid")   # mars-toggle-screen-record's
RECORDING_START = Path("/tmp/wf-recorder.start")


class Source:
    """on_change() once per main-loop turn, however many changes came in it."""

    def __init__(self, on_change):
        self.on_change = on_change
        self.queued = False

    def changed(self, *_):
        if not self.queued:
            self.queued = True
            GLib.idle_add(self.flush)

    def flush(self):
        self.queued = False
        self.update()
        self.on_change()
        return GLib.SOURCE_REMOVE

    def update(self) -> None:
        """Re-read what it shows (before on_change)."""


def watch_file(path: Path, fn) -> Gio.FileMonitor:
    """fn() when the file is written, replaced, created or deleted. (Its directory may not
    exist yet: GLib then looks for it every few seconds.)"""
    monitor = Gio.File.new_for_path(str(path)).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
    monitor.connect("changed", lambda *_: fn())
    return monitor


# ── Wi-Fi ──

class Network(Source):
    """kind: off | disconnected | connecting | connected; name (the network), bars (0-4,
    from iwd's signal-level agent: iwd says when the signal crosses a band, nothing asks),
    hotspot (Personal Hotspot is sharing). Rings the hotspot's doorbell (a notification) for
    a device waiting to join, as state.json says."""

    def __init__(self, on_change):
        super().__init__(on_change)
        self.kind, self.name, self.bars, self.hotspot = "off", "", 0, False
        self.manager = None
        self.agent_id = 0
        self.agent_for = None  # the station the signal agent is registered with
        self.levels = {}       # station path -> bars
        self.doorbell = Doorbell()
        self.hotspot_watch = watch_file(HOTSPOT_STATE, self.changed)
        Gio.DBusObjectManagerClient.new_for_bus(
            Gio.BusType.SYSTEM, Gio.DBusObjectManagerClientFlags.DO_NOT_AUTO_START, IWD, "/",
            None, None, None, self.ready, None)

    def ready(self, _src, result, _data):
        try:
            self.manager = Gio.DBusObjectManagerClient.new_for_bus_finish(result)
        except GLib.Error as e:
            log(f"iwd: {e.message}")
            return
        for signal in ("object-added", "object-removed", "interface-added", "interface-removed",
                       "interface-proxy-properties-changed"):
            self.manager.connect(signal, self.changed)
        self.manager.connect("notify::name-owner", self.owner_changed)
        self.changed()

    def owner_changed(self, *_):
        self.agent_for = None  # a restarted iwd forgot the agent
        self.changed()

    def first(self, iface: str):
        if not (self.manager and self.manager.get_name_owner()):
            return None, None
        for obj in sorted(self.manager.get_objects(), key=lambda o: o.get_object_path()):
            proxy = obj.get_interface(iface)
            if proxy is not None:
                return obj.get_object_path(), proxy
        return None, None

    def update(self) -> None:
        try:
            hs = json.loads(HOTSPOT_STATE.read_text())
            self.hotspot = hs.get("state") == "on"
            pending = hs.get("pending", []) if self.hotspot else []
        except (OSError, ValueError, AttributeError):
            self.hotspot, pending = False, []
        self.doorbell.ring(pending if isinstance(pending, list) else [])
        path, station = self.first(f"{IWD}.Station")
        _, device = self.first(f"{IWD}.Device")
        if device is None or not prop(device, "Powered", False) or station is None:
            self.kind, self.name = "off", ""
            return
        state = prop(station, "State", "disconnected")
        self.kind = {"connected": "connected", "roaming": "connected",
                     "connecting": "connecting"}.get(state, "disconnected")
        network = prop(station, "ConnectedNetwork")
        net = self.manager.get_interface(network, f"{IWD}.Network") if network else None
        self.name = prop(net, "Name", "") if net else ""
        if self.kind == "connected" and self.agent_for != path:
            self.register_agent(path)
        self.bars = self.levels.get(path, 4) if self.kind == "connected" else 0

    def register_agent(self, station: str) -> None:
        conn = self.manager.get_connection()
        if not self.agent_id:
            info = Gio.DBusNodeInfo.new_for_xml(SIGNAL_XML).interfaces[0]

            def method(_conn, _sender, _path, _iface, name, params, invocation):
                invocation.return_value(None)
                if name == "Changed":
                    dev, level = params.unpack()
                    self.levels[dev] = max(0, len(SIGNAL_FLOORS) - level)
                    self.changed()
                elif name == "Release":
                    self.agent_for = None
            self.agent_id = conn.register_object_with_closures2(SIGNAL_PATH, info, method, None, None)
        self.agent_for = station

        def done(c, result):
            try:
                c.call_finish(result)
            except GLib.Error as e:
                if "AlreadyExists" not in e.message:
                    log(f"signal agent: {e.message}")
                    self.agent_for = None
        conn.call(IWD, station, f"{IWD}.Station", "RegisterSignalLevelAgent",
                  GLib.Variant("(oan)", (SIGNAL_PATH, list(SIGNAL_FLOORS))), None,
                  Gio.DBusCallFlags.NONE, 5000, None, done)


# ── Bluetooth ──

class Bluetooth(Source):
    """kind: off | on | connected; devices (the connected ones' names)."""

    def __init__(self, on_change):
        super().__init__(on_change)
        self.kind, self.devices = "off", []
        self.bluez = Bluez(self.changed)

    def update(self) -> None:
        adapters = self.bluez.objects(ADAPTER)
        if not any(prop(a, "Powered", False) for _, a in adapters):
            self.kind, self.devices = "off", []
            return
        self.devices = [prop(d, "Alias") or prop(d, "Name") or "a device"
                        for _, d in self.bluez.objects(DEVICE) if prop(d, "Connected", False)]
        self.kind = "connected" if self.devices else "on"


# ── VPN ──

class Vpn(Source):
    """The daemon's bar JSON ({text, class, tooltip}): it writes the file on every change
    (vpn/waybar.py's bar_json); with no daemon there's nothing to show."""

    def __init__(self, on_change):
        super().__init__(on_change)
        self.state = {}
        self.monitor = watch_file(VPN_BAR, self.changed)
        self.update()

    def update(self) -> None:
        try:
            self.state = json.loads(VPN_BAR.read_text())
        except (OSError, ValueError):
            self.state = {}


# ── battery ──

def await_power_event(udev, poller: select.poll, timeout: float) -> bool:
    """Block until a power_supply uevent or the timeout (s). True after a power event, once
    its burst has settled (a plug brings several, tens of ms apart: one read after all of
    them); False on the timeout. Unrelated uevents don't reset the timeout."""
    deadline = time.monotonic() + timeout
    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0 or not poller.poll(remaining * 1000):
            return False
        if power_events(udev):
            time.sleep(0.2)
            power_events(udev)
            return True


class Battery(Source):
    """glyph, capacity, classes, tooltip; read on a thread (each read can wake the embedded
    controller: ~110 ms) when a power_supply uevent comes, or every BATTERY_EVERY s. Other
    uevents don't cause a read."""

    def __init__(self, on_change):
        super().__init__(on_change)
        self.text, self.classes, self.tooltip, self.capacity = "", [], "", None
        self.lock = threading.Lock()
        self.latest = None
        threading.Thread(target=self.run, name="bar-battery", daemon=True).start()

    def run(self) -> None:
        try:
            udev = uevents()
        except OSError as e:
            log(f"uevents: {e}")
            udev = None
        poller = select.poll()
        if udev:
            poller.register(udev, select.POLLIN)
        last, wait = None, BATTERY_EVERY
        while True:
            reading = self.read_now()
            if reading != last:
                last = reading
                with self.lock:
                    self.latest = reading
                self.changed()
            wait = BATTERY_SETTLE if await_power_event(udev, poller, wait) else BATTERY_EVERY

    @staticmethod
    def read_now():
        info = battery_info()
        if not info:
            return None
        ac, cap = on_ac(), info["capacity"]
        level = min(cap // 10, 9)
        glyph = GLYPHS_CHARGING[level] if info["charging"] else GLYPH_PLUGGED if ac else GLYPHS[level]
        classes = ["charging" if info["charging"] else "plugged" if ac else "discharging"]
        if not ac and cap <= SAVER_AT:
            classes.append("critical" if cap <= CRITICAL_AT else "warning")
        mode = MODES.get(read(PROFILE), ("",))[0]
        tooltip = f"{info['detail']}\n{mode} mode" if mode else info["detail"]
        return glyph, cap, tuple(classes), tooltip

    def update(self) -> None:
        with self.lock:
            reading = self.latest
        if reading is None:
            self.text, self.capacity, self.classes, self.tooltip = "", None, [], ""
        else:
            glyph, self.capacity, classes, self.tooltip = reading
            self.text, self.classes = glyph, list(classes)


# ── screen recording ──

class Recording(Source):
    """Whether mars-toggle-screen-record is recording, and for how long (seconds). The
    script says when it starts and stops (`mars-shell send bar recording`); while it
    records, a 1 s tick counts (and notices a recorder that died on its own)."""

    def __init__(self, on_change):
        super().__init__(on_change)
        self.since = None
        self.timer = 0
        self.update()
        self.sync_timer()

    def flush(self):
        super().flush()
        self.sync_timer()
        return GLib.SOURCE_REMOVE

    @property
    def seconds(self) -> int:
        return max(0, int(time.time() - self.since)) if self.since else 0

    def update(self) -> None:
        self.since = None
        try:
            pid = int(RECORDING_PID.read_text().split()[0])
            os.kill(pid, 0)
            self.since = float(RECORDING_START.read_text().split()[0])
        except (OSError, ValueError, IndexError):
            pass

    def sync_timer(self) -> None:
        if self.since and not self.timer:
            self.timer = GLib.timeout_add(1000, self.tick)
        elif not self.since and self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0

    def tick(self) -> bool:
        self.update()
        self.on_change()
        if self.since:
            return GLib.SOURCE_CONTINUE
        self.timer = 0
        return GLib.SOURCE_REMOVE
