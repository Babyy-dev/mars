#!/usr/bin/env python3
import importlib
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")
BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")
MODULES = "wifi,bluetooth,audio,display,vpn,power,media,inbox,launcher"
FIELDS = ("title", "kind", "sub", "glyph", "verbs", "stated", "weight", "level", "takes_level", "confirm")

Gio = importlib.import_module("gi.repository.Gio")
GLib = importlib.import_module("gi.repository.GLib")

sources = importlib.import_module("mars_shell.panels.bar.sources")
bluez = importlib.import_module("mars_shell.panels.bluetooth.bluez")
settings = importlib.import_module("mars_shell.panels.launcher.settings")
common, lyrics, players = (importlib.import_module(f"mars_shell.panels.media.{name}")
                           for name in ("common", "lyrics", "players"))


def manager(name):
    return Gio.DBusObjectManagerClient.new_for_bus_sync(
        Gio.BusType.SYSTEM, Gio.DBusObjectManagerClientFlags.DO_NOT_AUTO_START, name, "/", None, None, None)


def python_host(scratch: Path):
    for name in ("CHOICE", "KNOWN", "CLOCK", "OFFSET"):
        live = getattr(common, name)
        copy = scratch / live.name
        if live.exists():
            shutil.copy(live, copy)
        for mod in (common, players, lyrics):
            if hasattr(mod, name):
                setattr(mod, name, copy)
    net = sources.Network.__new__(sources.Network)
    net.manager, net.agent_for, net.levels = manager("net.connman.iwd"), None, {}
    net.doorbell = SimpleNamespace(ring=lambda pending: None)
    net.register_agent = lambda path: None
    bz = bluez.Bluez.__new__(bluez.Bluez)
    bz.manager = manager("org.bluez")
    vpn = sources.Vpn.__new__(sources.Vpn)
    bar = SimpleNamespace(network=net, bluetooth=SimpleNamespace(bluez=bz), vpn=vpn,
                          players=players.Players(keep_clock=False), inbox=None)
    host = SimpleNamespace(panels={"bar": bar}, panel=lambda name: None)
    return host, net, vpn


def python_things(host, net, vpn):
    sources.Network.update(net)
    sources.Vpn.update(vpn)
    out = []
    for t in settings.Settings(host).things():
        if t.key.startswith(("dnd", "chat:")):
            continue
        out.append({"key": t.key or t.title, "title": t.title, "kind": t.kind, "sub": t.sub, "glyph": t.glyph,
                    "verbs": sorted(t.verbs), "stated": t.stated, "weight": round(t.weight, 9),
                    "level": t.level() if t.level else None, "takes_level": t.set_level is not None,
                    "confirm": t.confirm})
    return out


class Ui:
    def __init__(self, path: Path):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.connect(str(path))
        self.file = self.sock.makefile("rwb")
        self.next = 0
        self.send({"t": "hello", "proto": 1, "role": "ui"})

    def send(self, msg):
        self.file.write(json.dumps(msg).encode() + b"\n")
        self.file.flush()

    def call(self, verb, args):
        self.next += 1
        cid = f"c{self.next}"
        self.send({"t": "cmd", "id": cid, "do": verb, "args": args})
        while True:
            msg = json.loads(self.file.readline())
            if msg.get("id") == cid:
                if msg["t"] != "ok":
                    raise RuntimeError(f"{verb}: {msg}")
                return msg.get("data", {})


def core_things(ui: Ui):
    out = []
    for t in ui.call("launcher.things", {})["things"]:
        if t["key"].startswith(("dnd", "chat:", "timer:")):
            continue
        t = dict(t, verbs=sorted(t["verbs"]), weight=round(t["weight"], 9))
        t["key"] = t["key"] or t["title"]
        out.append(t)
    return out


def source_of(key: str) -> str:
    return key.split(":")[0].split("-")[0]


def compare(py, core):
    differ = []
    by_key = {t["key"]: t for t in core}
    for t in py:
        c = by_key.pop(t["key"], None)
        if c is None:
            differ.append(f"{source_of(t['key'])}: only in Python")
            continue
        differ += [f"{source_of(t['key'])}: {f}" for f in FIELDS if t[f] != c[f]]
    differ += [f"{source_of(k)}: only in core" for k in by_key]
    order_py = [t["key"] for t in py if not t["key"].startswith("wifi:")]
    order_core = [t["key"] for t in core if not t["key"].startswith("wifi:")]
    if order_py != order_core:
        differ.append("order (Wi-Fi networks aside)")
    return differ


def pump(seconds: float):
    ctx = GLib.MainContext.default()
    end = time.time() + seconds
    while time.time() < end:
        ctx.iteration(False)
        time.sleep(0.02)


def main():
    rounds = int(sys.argv[1]) if len(sys.argv) > 1 else 3
    scratch = Path(tempfile.mkdtemp(prefix="mars-launcher-sbs-"))
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "test", "--dir", str(scratch / "core"), "--modules", MODULES,
                             "--observe"], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                            stderr=open(scratch / "core.log", "w"))
    try:
        host, net, vpn = python_host(scratch)
        settings.Audio.shared().start()
        pump(3)
        ui = Ui(scratch / "core" / "core.sock")
        ui.call("ui.shown", {"surfaces": ["launcher"]})
        pump(2)
        total = 0
        for n in range(rounds):
            py, co = python_things(host, net, vpn), core_things(ui)
            differ = compare(py, co)
            total += len(differ)
            print(f"round {n + 1}: Python {len(py)} Things, core {len(co)}; {len(differ)} differ"
                  + (": " + ", ".join(sorted(set(differ))) if differ else ""), flush=True)
            pump(5)
        print(f"{rounds} rounds, {total} differences")
    finally:
        core.terminate()
        core.wait(5)
        shutil.rmtree(scratch, ignore_errors=True)


if __name__ == "__main__":
    main()
