#!/usr/bin/env python3
"""Reference probe for wifi and bluetooth (INTERFACE.md 7.3): what today's Python shows,
strictly reading iwd and BlueZ.

    python3 -I sidebyside/net_probe.py [EVERY_S]

Gio object managers on the system bus (DO_NOT_AUTO_START: nothing is started), the panels'
own read/draw code on the goldens' stand-ins (make_net.py's, which draw into plain
objects), and the bar's sources' update() with their agent registration and doorbell
replaced by no-ops. The only method calls are the getters the core makes too:
GetOrderedNetworks (once, and after a scan iwd finishes) and GetDiagnostics (each sample);
the addresses come from iwd.py's addresses() (ip, resolvectl: reads), once. Nothing is
registered, scanned, discovered or set. One JSON line per sample.
"""

import json
import sys
import time
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "goldens"))
warnings.simplefilter("ignore")

import make_net as mk
from gi.repository import Gio, GLib

from mars_shell.panels.bar import sources
from mars_shell.panels.wifi import hotspot, iwd as iwdmod

real_clock = __import__("datetime").datetime
iwdmod.datetime = real_clock
every = float(sys.argv[1]) if len(sys.argv) > 1 else 5.0


def manager(name):
    return Gio.DBusObjectManagerClient.new_for_bus_sync(
        Gio.BusType.SYSTEM, Gio.DBusObjectManagerClientFlags.DO_NOT_AUTO_START, name, "/", None, None, None)


iwd_m, bz_m = manager("net.connman.iwd"), manager("org.bluez")
bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)


def getter(path, iface, method):
    """A getter on iwd (never auto-starting it); None when it can't answer."""
    try:
        return bus.call_sync("net.connman.iwd", path, iface, method, None, None,
                             Gio.DBusCallFlags.NO_AUTO_START, 5000, None).unpack()[0]
    except GLib.Error:
        return None


stand_w, stand_b = mk.wifi_stand(), mk.bt_stand()
signals, scanning, info, info_for = {}, False, {}, None


def wifi_sample():
    global signals, scanning, info, info_for
    stand_w.iwd = mk.SimpleNamespace(manager=iwd_m)
    for name in ("running", "objects", "get"):
        setattr(stand_w.iwd, name, getattr(iwdmod.Iwd, name).__get__(stand_w.iwd))
    stand_w.signals = signals
    s = stand_w.read()
    if s.device and s.state not in iwdmod.OFFLINE and (not signals or (scanning and not s.scanning)):
        got = getter(s.device, iwdmod.STATION, "GetOrderedNetworks")
        if got is not None:
            signals = {p: lvl / 100 for p, lvl in got}
    scanning = s.scanning
    diag = getter(s.device, iwdmod.DIAG, "GetDiagnostics") if s.state in ("connected", "roaming") else None
    if s.state in ("connected", "roaming") and info_for != s.connected:
        info, info_for = iwdmod.addresses(s.ifname), s.connected
    hs = hotspot.state()
    clients = len(hotspot.clients()) if hs.get("state") == "on" else 0
    objs = {o.get_object_path(): {p.get_interface_name(): {k: p.get_cached_property(k).unpack()
                                                         for k in p.get_cached_property_names()}
                                  for p in o.get_interfaces()} for o in iwd_m.get_objects()} \
        if iwd_m.get_name_owner() else None
    _, view = mk.wifi_case(objs, signals, diag, info, hs, clients, stand_w)
    return {"view": view, "bar": mk.bar_wifi(objs, hs if Path(hotspot.STATE).exists() else None),
            "signals": signals, "diag": diag, "info": info, "hs": hs, "clients": clients, "objects": objs}


def bt_sample():
    objs = {o.get_object_path(): {p.get_interface_name(): {k: p.get_cached_property(k).unpack()
                                                         for k in p.get_cached_property_names()}
                                  for p in o.get_interfaces()} for o in bz_m.get_objects()} \
        if bz_m.get_name_owner() else None
    return {"view": mk.bt_case(objs, stand_b), "bar": mk.bar_bt(objs)}


ctx = GLib.MainContext.default()
while True:
    end = time.time() + every
    while time.time() < end:
        ctx.iteration(False)
        time.sleep(0.02)
    print(json.dumps({"t": time.time(), "wifi": wifi_sample(), "bt": bt_sample()}, ensure_ascii=False, default=str),
          flush=True)
