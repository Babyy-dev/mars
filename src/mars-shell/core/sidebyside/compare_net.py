#!/usr/bin/env python3
"""Side by side on the live machine, wifi and bluetooth (INTERFACE.md 7.3): a dev core
beside the live shell against today's Python, both strictly reading iwd and BlueZ.

    python3 -I sidebyside/compare_net.py [SECONDS] [EVERY_S]     (defaults 120, 5)

A dev core (`--modules wifi,bluetooth`: observe mode; it calls only GetManagedObjects,
GetOrderedNetworks and GetDiagnostics, never auto-starting anything) is told the two panels
show; net_probe.py runs today's Python the same way. Each time the probe prints, the core is
sampled with `mars-core-ctl --dev snap`, put in the probe's terms (as the goldens tests do),
and every field that differs is printed with both values. The joined network's live numbers
(RSSI, bitrate) are read by each side at its own moment, so they can differ by a step.
The dev core and the probe are stopped at the end.
"""

import json
import os
import signal
import socket
import subprocess
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")
RUN = Path(os.environ["XDG_RUNTIME_DIR"]) / "mars-dev"


def ctl(*args):
    out = subprocess.run([str(BIN / "mars-core-ctl"), "--dev", *args], capture_output=True, text=True, timeout=5)
    if out.returncode != 0:
        raise RuntimeError(f"mars-core-ctl {' '.join(args)}: {out.stderr.strip()}")
    return json.loads(out.stdout)


def alive(pid):
    try:
        os.kill(pid, 0)
        return True
    except ProcessLookupError:
        return False


def start_core():
    pidfile = RUN / "core.pid"
    if pidfile.exists():
        try:
            if alive(int(pidfile.read_text().split()[0])):
                sys.exit("a dev core is already running; stop it first")
        except (ValueError, IndexError):
            pass
    log = open(RUN / "compare_net.core.log", "w")
    env = dict(os.environ, MARS_CORE_LOG="info")
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "dev", "--modules", "wifi,bluetooth"], env=env,
                            stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)
    for _ in range(100):
        if (RUN / "core.sock").exists():
            try:
                ctl("snap", "core.modules")
                return core
            except (RuntimeError, ValueError):
                pass
        time.sleep(0.05)
    core.kill()
    sys.exit("the dev core didn't come up ($XDG_RUNTIME_DIR/mars-dev/compare_net.core.log)")


def ui_shown():
    """A ui connection saying the Wi-Fi and Bluetooth panels show; kept open (its going clears it)."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(str(RUN / "core.sock"))
    s.sendall(json.dumps({"t": "hello", "proto": 1, "role": "ui"}).encode() + b"\n")
    s.sendall(json.dumps({"t": "cmd", "id": "1", "do": "ui.shown", "args": {"surfaces": ["wifi", "bluetooth"]}}).encode() + b"\n")

    def drain():
        try:
            while s.recv(65536):
                pass
        except OSError:
            pass

    threading.Thread(target=drain, daemon=True).start()
    return s


def row(title, lead, sub, value, lock, tooltip, value_tooltip, info, on):
    return {"row": {"title": title, "lead": lead, "sub": sub, "value": value, "lock": lock, "tooltip": tooltip,
                    "value_tooltip": value_tooltip, "info": info, "on": on}}


def core_wifi():
    m, rows, saved, b = ctl("snap", "wifi"), ctl("snap", "wifi.networks"), ctl("snap", "wifi.saved"), ctl("snap", "wifi.bar")
    cur = m.get("current")
    main = {"glyph": m["glyph"], "on": m["on"], "sub": m.get("sub", ""), "switch": m["switch"], "switchable": m["switchable"],
            "current": {"title": cur["name"], "lead": cur["glyph"], "sub": cur["sub"]} if cur else None,
            "lists": m["lists"], "more": m["more"], "scanning": m["scanning"], "saved": m["saved"], "hotspot": m["hotspot"]}
    if m["lists"]:
        main["list_title"] = m["list_title"]
        items, known_any, said = [], any(r["group"] == "known" for r in rows), False
        for r in rows:
            if r["group"] == "other" and known_any and not said:
                items.append({"label": "Other Networks"})
                said = True
            items.append(row(r["name"], r["glyph"], r.get("sub"), None, r["lock"], r["tooltip"], None, False, False))
        if m.get("list_empty"):
            items.append({"label": m["list_empty"]})
        main["list"] = items
    sv = [row(r["name"], None, r.get("sub"), None, False, None, None, False, False)["row"] for r in saved] or \
        [row("None yet", None, None, None, False, None, None, False, False)["row"]]
    bar = {"kind": b["kind"], "name": b.get("name", ""), "bars": b["bars"], "hotspot": b["hotspot"], "glyph": b["glyph"], "tip": b["tooltip"]}
    return {"main": main, "saved": sv, "bar": bar, "link": ctl("snap", "wifi.link")}


def core_bt():
    m, rows, b = ctl("snap", "bluetooth"), ctl("snap", "bluetooth.devices"), ctl("snap", "bluetooth.bar")

    def r_(r):
        return row(r["name"], r["glyph"], r.get("sub"), r.get("value"), False, None, r.get("value_tooltip"), r["info"],
                   r["connected"])

    main = {"glyph": m["glyph"], "on": m["on"], "sub": m.get("sub", ""), "switch": m["switch"], "switchable": m["switchable"],
            "empty": m.get("unavailable") is not None, "why": m.get("unavailable"), "lists": m["on"], "discovering": m["discovering"]}
    if m["on"]:
        main["mine_head"] = m["mine"]
        main["mine"] = [r_(r) for r in rows if r["group"] == "mine"]
        others = [r_(r) for r in rows if r["group"] == "others"]
        if m.get("others_empty"):
            others.append({"label": m["others_empty"]})
        main["others"] = others
    return {"main": main, "bar": {"kind": b["kind"], "devices": b["devices"], "glyph": b["glyph"], "tip": b["tooltip"]}}


def diff(prefix, a, b, out):
    if isinstance(a, dict) and isinstance(b, dict):
        for k in sorted(set(a) | set(b)):
            diff(f"{prefix}.{k}", a.get(k), b.get(k), out)
    elif a != b:
        out.append((prefix, a, b))


def main():
    seconds = float(sys.argv[1]) if len(sys.argv) > 1 else 120
    every = sys.argv[2] if len(sys.argv) > 2 else "5"
    core = start_core()
    ui = probe = None
    samples, diffs = 0, {}
    try:
        ui = ui_shown()
        time.sleep(2.0)
        probe = subprocess.Popen([sys.executable, "-I", str(HERE / "net_probe.py"), every], stdout=subprocess.PIPE,
                                 text=True, start_new_session=True)
        end = time.time() + seconds
        for line in probe.stdout:
            py = json.loads(line)
            w, b = core_wifi(), core_bt()
            samples += 1
            found = []
            diff("wifi.main", py["wifi"]["view"]["main"], w["main"], found)
            diff("wifi.saved", py["wifi"]["view"]["saved"], w["saved"], found)
            diff("wifi.bar", py["wifi"]["bar"], w["bar"], found)
            diff("bt.main", py["bt"]["view"]["main"], b["main"], found)
            diff("bt.bar", py["bt"]["bar"], b["bar"], found)
            joined = next((d for d in py["wifi"]["view"]["details"] if d.get("joined")), None)
            if joined:
                for k in ("signal", "band", "speed", "security", "time", "bssid", "ip4", "ip6", "router", "dns"):
                    if k in joined and joined[k] != w["link"].get(k):
                        found.append((f"wifi.link.{k}", joined[k], w["link"].get(k)))
            stamp = time.strftime("%H:%M:%S", time.localtime(py["t"]))
            m = py["wifi"]["view"]["main"]
            if not found:
                print(f"{stamp} same: Wi-Fi {m['sub']!r}, {len(m.get('list', []))} list items; Bluetooth "
                      f"{py['bt']['view']['main']['sub']!r}, bar {py['bt']['bar']['tip']!r}", flush=True)
            for field, a, b_ in found:
                diffs[field] = diffs.get(field, 0) + 1
                print(f"{stamp} DIFF {field}\n    python: {a!r}\n    core:   {b_!r}", flush=True)
            if time.time() >= end:
                break
    finally:
        if probe:
            probe.send_signal(signal.SIGTERM)
            probe.wait(timeout=5)
        if ui:
            ui.close()
        pid = int((RUN / "core.pid").read_text().split()[0]) if (RUN / "core.pid").exists() else core.pid
        os.kill(pid, signal.SIGTERM)
        core.wait(timeout=5)
        print(f"\n{samples} samples over {seconds:.0f} s; fields that differed: {diffs or 'none'}")
        print(f"dev core {pid} stopped: {core.poll() is not None}; probe stopped: {probe.poll() is not None if probe else True}")


if __name__ == "__main__":
    main()
