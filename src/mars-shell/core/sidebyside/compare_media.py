#!/usr/bin/env python3
"""Side by side on the live machine, media (INTERFACE.md 7.3): a dev core beside the live
shell against today's Python, both only reading.

    python3 -I sidebyside/compare_media.py [SECONDS] [EVERY_S] [--fake]   (defaults 120, 5)

--fake: on a private bus of its own with fake_mpris.py playing and changing (pause, play,
seek, next track, forgotten art and length) every 15 s, for when nothing plays here.

A dev core (`--modules media`: observe mode, everything under $XDG_RUNTIME_DIR/mars-dev,
the session bus read only: no names claimed, no player's method called) is started with
copies of the live runtime files (the choice, the per-track memory, the clock, the lyrics
shift) in its own dir and a copy of ~/.cache/mars-media's lookups in its cache, and told the
media panel shows (so it looks the lyrics up; it has no network: what isn't cached stays
"offline"). media_probe.py runs today's Python the same way (copies, no network). Each time
the probe prints, the core is sampled with `mars-core-ctl --dev snap`, and every field that
differs is printed with both values. Positions are compared within 1 s (they are sampled
moments apart). The dev core and the probe are stopped at the end.
"""

import json
import os
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")
RUNTIME = Path(os.environ["XDG_RUNTIME_DIR"])
RUN = RUNTIME / "mars-dev"
LIVE_CACHE = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "mars-media"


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
    log = open(RUN / "compare_media.core.log", "w")
    env = dict(os.environ, MARS_CORE_LOG="info")
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "dev", "--modules", "media"], env=env,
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
    sys.exit("the dev core didn't come up ($XDG_RUNTIME_DIR/mars-dev/compare_media.core.log)")


def ui_shown():
    """A ui connection saying the media panel shows; kept open (its going clears it)."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(str(RUN / "core.sock"))
    s.sendall(json.dumps({"t": "hello", "proto": 1, "role": "ui"}).encode() + b"\n")
    s.sendall(json.dumps({"t": "cmd", "id": "1", "do": "ui.shown", "args": {"surfaces": ["media"]}}).encode() + b"\n")

    def drain():
        try:
            while s.recv(65536):
                pass
        except OSError:
            pass

    threading.Thread(target=drain, daemon=True).start()
    return s


def seed(scratch: Path):
    """Copies of the live files, for the core (its dir) and the probe (scratch)."""
    RUN.mkdir(parents=True, exist_ok=True)
    for name in ("mars-media-player", "mars-media-tracks.json", "mars-media-clock.json", "mars-media-offset.json"):
        if (RUNTIME / name).exists():
            shutil.copy(RUNTIME / name, RUN / name)
    for sub in ("lyrics", "nonmusic", "autosync"):
        for dest in (RUN / "cache/mars-media" / sub, scratch / "cache-mars-media" / sub):
            shutil.rmtree(dest, ignore_errors=True)
            if (LIVE_CACHE / sub).exists():
                shutil.copytree(LIVE_CACHE / sub, dest)


def core_view():
    n, tabs, ly = ctl("snap", "media.now"), ctl("snap", "media.players"), ctl("snap", "media.lyrics")
    now = None
    if n.get("player"):
        now = {k: n.get(k) for k in ("player", "status", "title", "subtitle", "bar_label", "identity", "length", "position", "can")}
        now["bar_tooltip"] = n.get("bar_tooltip") if n.get("status") in ("Playing", "Paused") else None
        if now["position"] is not None and n.get("rate"):
            now["position"] += time.time() - n["position_ts"] / 1000
    lyrics = None
    if n.get("player"):
        state = ly.get("state")
        lyrics = {"key": ly.get("key"), "state": state if state != "none" else None,
                  "count": len(ly.get("lines") or ly.get("plain") or [])}
    return {"tabs": [{"id": t["id"], "identity": t["identity"], "title": t["title"]} for t in tabs], "now": now, "lyrics": lyrics}


def differences(py, core):
    out = []
    if py["tabs"] != core["tabs"]:
        out.append(("tabs", py["tabs"], core["tabs"]))
    a, b = py["now"], core["now"]
    if (a is None) != (b is None):
        out.append(("now", a, b))
    elif a:
        for k in a:
            if k == "position":
                if (a[k] is None) != (b[k] is None) or (a[k] is not None and abs(a[k] - b[k]) > 1.0):
                    out.append((k, a[k], b[k]))
            elif a[k] != b[k]:
                out.append((k, a[k], b[k]))
    if py["lyrics"] != core["lyrics"] and (py["lyrics"] or core["lyrics"]):
        out.append(("lyrics", py["lyrics"], core["lyrics"]))
    return out


def private_bus(scratch: Path):
    conf = scratch / "bus.conf"
    conf.write_text(f"""<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>unix:path={scratch}/bus</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*" eavesdrop="true"/><allow eavesdrop="true"/><allow own="*"/></policy>
</busconfig>""")
    bus = subprocess.Popen(["dbus-daemon", f"--config-file={conf}", "--nofork", "--nopidfile"], stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL, start_new_session=True)
    for _ in range(100):
        if (scratch / "bus").exists():
            break
        time.sleep(0.05)
    os.environ["DBUS_SESSION_BUS_ADDRESS"] = f"unix:path={scratch}/bus"
    os.environ["MARS_CORE_HTTP_REPLAY"] = str(HERE.parent / "daemon/tests/fixtures/http")
    fake = subprocess.Popen([sys.executable, "-I", str(HERE / "fake_mpris.py"), "15"], start_new_session=True)
    time.sleep(0.5)
    return bus, fake


def main():
    args = [a for a in sys.argv[1:] if a != "--fake"]
    seconds = float(args[0]) if args else 120
    every = args[1] if len(args) > 1 else "5"
    scratch = Path(tempfile.mkdtemp(prefix="mars-media-probe-"))
    seed(scratch)
    extra = private_bus(scratch) if "--fake" in sys.argv else ()
    core = start_core()
    ui = probe = None
    samples, diffs, playing = 0, {}, 0
    try:
        ui = ui_shown()
        time.sleep(1.0)
        probe = subprocess.Popen([sys.executable, "-I", str(HERE / "media_probe.py"), str(scratch), every],
                                 stdout=subprocess.PIPE, text=True, start_new_session=True)
        end = time.time() + seconds
        for line in probe.stdout:
            py = json.loads(line)
            c = core_view()
            samples += 1
            playing += bool(py["now"])
            found = differences(py, c)
            stamp = time.strftime("%H:%M:%S", time.localtime(py["t"]))
            if not found:
                what = f"{py['now']['title']} ({py['now']['status']})" if py["now"] else "nothing playing"
                print(f"{stamp} same: {what}, {len(py['tabs'])} tabs, lyrics {(py['lyrics'] or {}).get('state')}", flush=True)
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
        for proc in reversed(extra):
            proc.terminate()
            proc.wait(timeout=5)
        shutil.rmtree(scratch, ignore_errors=True)
        print(f"\n{samples} samples over {seconds:.0f} s ({playing} with something shown); fields that differed: {diffs or 'none'}")
        print(f"dev core {pid} stopped: {core.poll() is not None}; probe stopped: {probe.poll() is not None if probe else True}")


if __name__ == "__main__":
    main()
