#!/usr/bin/env python3
"""Side by side on the live machine, power (INTERFACE.md 7.3): a dev core beside the live
shell against today's Python, both only reading.

    python3 -I sidebyside/compare_power.py [SECONDS] [EVERY_S]     (defaults 120, 5)

It starts a dev core (`mars-core --profile dev --modules power`: observe mode, everything
under $XDG_RUNTIME_DIR/mars-dev, no bus names) that reads the live state files
(MARS_POWER_STATE_DIR=~/.local/state/mars; it writes nothing), tells it the battery panel
shows (a ui connection: ui.shown ["power"], so it also reads the details and the CPU line
as the open panel does), and runs power_probe.py. Each time the probe prints a sample, the
core is sampled with `mars-core-ctl --dev snap`, both are put in the stand-in panel's
terms (as the goldens test does), and every field that differs is printed with both
values. At the end the dev core and the probe are stopped (pid file, then checked gone).

The binaries are the release builds in ~/.cache/mars/core-target (MARS_CORE_BIN to change).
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
PANEL_FIRST_READINGS = 1.0
RUN = Path(os.environ["XDG_RUNTIME_DIR"]) / "mars-dev"
STATE = Path(os.environ.get("XDG_STATE_HOME") or Path.home() / ".local/state") / "mars"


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
    log = open(RUN / "compare_power.core.log", "w")
    env = dict(os.environ, MARS_POWER_STATE_DIR=str(STATE), MARS_CORE_LOG="info")
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "dev", "--modules", "power"], env=env,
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
    sys.exit("the dev core didn't come up ($XDG_RUNTIME_DIR/mars-dev/compare_power.core.log)")


def ui_shown():
    """A ui connection saying the power panel shows; kept open (its going clears it)."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(str(RUN / "core.sock"))
    s.sendall(json.dumps({"t": "hello", "proto": 1, "role": "ui"}).encode() + b"\n")
    s.sendall(json.dumps({"t": "cmd", "id": "1", "do": "ui.shown", "args": {"surfaces": ["power"]}}).encode() + b"\n")

    def drain():
        try:
            while s.recv(65536):
                pass
        except OSError:
            pass

    threading.Thread(target=drain, daemon=True).start()
    return s


def core_view():
    """The core's topics in the stand-in panel's terms (as power/goldens.rs maps them)."""
    t = time.time()
    b, m, lim = ctl("snap", "power.battery"), ctl("snap", "power.mode"), ctl("snap", "power.limit")
    fw, d, cpu = ctl("snap", "power.firmware"), ctl("snap", "power.details"), ctl("snap", "power.cpu")
    if not b.get("present"):
        return {"t": t, "info": None, "bar": None, "panel": {}}
    info = {k: b[k] for k in ("capacity", "status", "detail", "limit", "charging", "draining")}
    classes = [b["class"]] + (["critical"] if b["critical"] else ["warning"] if b["warning"] else [])
    bar = [b["glyph"], b["capacity"], classes, b["tooltip"]]
    panel = {"glyph": b["panel_glyph"], "pct": f"{b['capacity']}%", "detail": b["detail"], "footer": b["footer"],
             "bar": [k for k in ("charging", "low") if b[k]]}
    if m["profiles"]:
        panel["note"] = m["note"]
        panel["cpu"] = cpu.get("text")
        panel["active"] = [p["id"] for p in m["profiles"] if p["id"] == m["current"]]
    if lim["supported"]:
        panel["limit"] = [f"{lim['limit']}%", lim["hint"], lim["once_shown"], lim["once"]]
    panel["switches"] = {r["id"]: r["on"] for r in fw}
    if d.get("open"):
        panel["rows"] = {"charger": d.get("charger"), "sleep": d.get("last_sleep"), "capacity": d.get("capacity")}
        panel["graph"] = len(d.get("history", [])) >= 2
        panel["hist_len"] = len(d.get("history", []))
    return {"t": t, "info": info, "bar": bar, "panel": panel, "profile": m["current"]}


def differences(py, core):
    out = []
    if (py["info"] is None) != (core["info"] is None):
        return [("battery", py["info"], core["info"])]
    if py["info"] is None:
        return out
    for k, v in core["info"].items():
        if py["info"].get(k) != v:
            out.append((f"info.{k}", py["info"].get(k), v))
    for i, name in enumerate(("glyph", "capacity", "classes", "tooltip")):
        if py["bar"][i] != core["bar"][i]:
            out.append((f"bar.{name}", py["bar"][i], core["bar"][i]))
    for k in sorted(set(py["panel"]) | set(core["panel"])):
        a, b = py["panel"].get(k), core["panel"].get(k)
        if a != b:
            out.append((f"panel.{k}", a, b))
    if py.get("profile") != core.get("profile"):
        out.append(("profile", py.get("profile"), core.get("profile")))
    return out


def main():
    seconds = float(sys.argv[1]) if len(sys.argv) > 1 else 120
    every = sys.argv[2] if len(sys.argv) > 2 else "5"
    core = start_core()
    ui = probe = None
    samples, diffs = 0, {}
    try:
        ui = ui_shown()
        time.sleep(PANEL_FIRST_READINGS)
        probe = subprocess.Popen([sys.executable, "-I", str(HERE / "power_probe.py"), every], stdout=subprocess.PIPE,
                                 text=True, start_new_session=True)
        end = time.time() + seconds
        for line in probe.stdout:
            py = json.loads(line)
            c = core_view()
            samples += 1
            found = differences(py, c)
            stamp = time.strftime("%H:%M:%S", time.localtime(py["t"]))
            if not found:
                print(f"{stamp} same ({len(c['panel'])} panel fields, the bar, the battery)", flush=True)
            for field, a, b in found:
                diffs[field] = diffs.get(field, 0) + 1
                print(f"{stamp} DIFF {field}\n    python: {a!r}\n    core:   {b!r}", flush=True)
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
        gone = not alive(pid) or core.poll() is not None
        print(f"\n{samples} samples over {seconds:.0f} s; fields that differed: {diffs or 'none'}")
        print(f"dev core {pid} stopped: {gone}; probe stopped: {probe.poll() is not None if probe else True}")


if __name__ == "__main__":
    main()
