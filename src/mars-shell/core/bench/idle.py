#!/usr/bin/env python3
import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")
RUN = Path(os.environ["XDG_RUNTIME_DIR"]) / "mars-dev"
FLAG = Path(os.environ["XDG_RUNTIME_DIR"]) / "mars-next-measuring"


def ctl(*args, **kw):
    return subprocess.run([str(BIN / "mars-core-ctl"), "--dev", *args], capture_output=True, text=True, timeout=5, **kw)


def counts(pid):
    switches = runs = 0
    for task in Path(f"/proc/{pid}/task").iterdir():
        try:
            for line in (task / "status").read_text().splitlines():
                if line.startswith(("voluntary_ctxt_switches", "nonvoluntary_ctxt_switches")):
                    switches += int(line.split()[1])
            runs += int((task / "schedstat").read_text().split()[2])
        except (OSError, ValueError, IndexError):
            pass
    threads = len(list(Path(f"/proc/{pid}/task").iterdir()))
    return switches, runs, threads


def pss_kb(pid):
    for line in Path(f"/proc/{pid}/smaps_rollup").read_text().splitlines():
        if line.startswith("Pss:"):
            return int(line.split()[1])
    return 0


def private_player(scratch):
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
    fake = subprocess.Popen([sys.executable, "-I", str(Path(__file__).resolve().parents[1] / "sidebyside/fake_mpris.py"),
                             "100000"], start_new_session=True)
    time.sleep(0.5)
    return [fake, bus]


def ui_shown(surface):
    import socket
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(str(RUN / "core.sock"))
    s.sendall(json.dumps({"t": "hello", "proto": 1, "role": "ui"}).encode() + b"\n")
    s.sendall(json.dumps({"t": "cmd", "id": "1", "do": "ui.shown", "args": {"surfaces": [surface]}}).encode() + b"\n")
    return s


def main():
    import tempfile
    argv = sys.argv[1:]
    playing = "--playing" in argv
    shown = argv[argv.index("--shown") + 1] if "--shown" in argv else None
    plain = [a for i, a in enumerate(argv) if not a.startswith("--") and (i == 0 or argv[i - 1] != "--shown")]
    seconds = float(plain[0]) if plain else 120
    scratch = Path(tempfile.mkdtemp(prefix="mars-idle-"))
    extra = private_player(scratch) if playing else []
    while FLAG.exists():
        time.sleep(30)
    if (RUN / "core.sock").exists() and ctl("topics").returncode == 0:
        sys.exit("a dev core is already running; stop it first")
    log = open(RUN / "idle.core.log", "w") if RUN.exists() else subprocess.DEVNULL
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "dev"], stdin=subprocess.DEVNULL, stdout=log,
                            stderr=log, start_new_session=True, env=dict(os.environ, MARS_CORE_LOG="warn"))
    sub = None
    try:
        for _ in range(100):
            out = ctl("topics")
            if out.returncode == 0:
                break
            time.sleep(0.05)
        topics = [line.split("\t")[0] for line in out.stdout.splitlines() if line]
        monitors = json.loads(ctl("snap", "hypr.monitors").stdout or "[]")
        first = monitors[0]["name"] if monitors and isinstance(monitors[0], dict) and "name" in monitors[0] else "eDP-1"
        topics = [t.replace("/*", f"/{first}") for t in topics]
        sub = subprocess.Popen([str(BIN / "mars-core-ctl"), "--dev", "sub", *topics], stdout=subprocess.DEVNULL,
                               stderr=subprocess.DEVNULL, start_new_session=True)
        ui = ui_shown(shown) if shown else None
        time.sleep(10)
        pid = core.pid
        s0, r0, _ = counts(pid)
        t0 = time.monotonic()
        time.sleep(seconds)
        s1, r1, threads = counts(pid)
        dt = time.monotonic() - t0
        result = {
            "topics": len(topics), "seconds": round(dt, 1), "threads": threads,
            "wakeups_per_s": round((s1 - s0) / dt, 2), "runs_per_s": round((r1 - r0) / dt, 2),
            "pss_kb": pss_kb(pid), "rss_kb": int(next(l for l in Path(f"/proc/{pid}/status").read_text().splitlines()
                                                    if l.startswith("VmRSS")).split()[1]),
            "modules": [m["id"] for m in json.loads(ctl("snap", "core.modules").stdout or "[]")],
            "playing": playing, "shown": shown,
            "media": (json.loads(ctl("snap", "media.now").stdout or "{}") or {}).get("title"),
        }
        if ui:
            ui.close()
        print(json.dumps(result))
    finally:
        if sub:
            sub.send_signal(signal.SIGTERM)
            sub.wait(timeout=5)
        core.send_signal(signal.SIGTERM)
        core.wait(timeout=5)
        for proc in extra:
            proc.terminate()
            proc.wait(timeout=5)
        import shutil
        shutil.rmtree(scratch, ignore_errors=True)
        print(f"stopped: core {core.poll() is not None}, subscriber {sub.poll() is not None if sub else True}", file=sys.stderr)


if __name__ == "__main__":
    main()
