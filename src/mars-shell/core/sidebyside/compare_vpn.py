#!/usr/bin/env python3
"""Side by side for the VPN (INTERFACE.md 7.3): the core's `vpn` topic against today's
Python on this machine's real files, both only reading them.

    python3 -I sidebyside/compare_vpn.py [SECONDS] [EVERY]     (default 30 s, every 3 s)

A test-profile core (`--modules vpn --observe`, its own dir; it reads the real
/sys/class/net, /var/lib/mars-vpn, /run/mars-vpn and ~/.local/state/mars) is sampled
against, each time:
  - the live daemon's bar file ($XDG_RUNTIME_DIR/mars-vpn/bar.json: what the bar shows now)
  - panels/vpn's bar_json() and status() and `mars-vpn status`'s line, computed now
  - the panel's main page as it would open (make_vpn.py's panel_view on the real files; its
    exit is the saved one when fresh, else "Checking…": core shows a stale one too, so a
    stale exit is reported apart, not as a difference)
Nothing is printed of the contents (server names, addresses, places, networks): a
difference names the field and the sample. Everything started is stopped at the end.
"""

import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
sys.path.insert(0, str(HERE.parent / "goldens"))
BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")
RUN = Path(os.environ["XDG_RUNTIME_DIR"])

import make_vpn
from mars_shell.panels.vpn import bar, places, state, tunnel

make_vpn.tunnel.time = time
make_vpn.panel.time = time
make_vpn.panel.os = os
make_vpn.HELPER_THERE[0] = os.path.exists(state.HELPER)


def ctl(d, *args):
    out = subprocess.run([str(BIN / "mars-core-ctl"), "--dir", str(d), *args], capture_output=True, text=True, timeout=5)
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip())
    return json.loads(out.stdout)


def python_side():
    state._json_cache.clear()
    places._profiles_cache = (None, [])
    s = tunnel.status()
    try:
        live = json.loads((RUN / "mars-vpn/bar.json").read_text())
    except (OSError, ValueError):
        live = None
    return {"status": s, "bar": json.loads(bar.bar_json()), "live": live,
            "cli": s["kind"] + (f": {places.describe(s['name'])}" if s["name"] else ""),
            "panel": make_vpn.panel_view()}


def main():
    secs = float(sys.argv[1]) if len(sys.argv) > 1 else 30
    every = float(sys.argv[2]) if len(sys.argv) > 2 else 3
    d = Path(tempfile.mkdtemp(prefix="mars-vpn-cmp-"))
    log = open(d / "core.log", "w")
    env = dict(os.environ)
    env.pop("MARS_SYSROOT", None)
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "test", "--dir", str(d), "--modules", "vpn", "--observe"],
                            stdin=subprocess.DEVNULL, stdout=log, stderr=log, env=env)
    samples = diffs = stale = 0
    kinds = set()
    try:
        for _ in range(100):
            if (d / "core.sock").exists():
                break
            time.sleep(0.05)
        end = time.monotonic() + secs
        while time.monotonic() < end:
            c = ctl(d, "snap", "vpn")
            p = python_side()
            if not c.get("ready"):
                time.sleep(0.2)
                continue
            samples += 1
            kinds.add(c["kind"])
            pairs = [("kind", c["kind"], p["status"]["kind"]), ("name", c.get("name"), p["status"]["name"]),
                     ("cli", c["cli"], p["cli"]),
                     ("bar.glyph", c["bar"]["glyph"], p["bar"]["text"]), ("bar.class", c["bar"]["class"], p["bar"]["class"]),
                     ("bar.tooltip", c["bar"]["tooltip"], p["bar"]["tooltip"])]
            if p["live"] is not None:
                pairs += [("live bar.glyph", c["bar"]["glyph"], p["live"].get("text")),
                          ("live bar.class", c["bar"]["class"], p["live"].get("class")),
                          ("live bar.tooltip", c["bar"]["tooltip"], p["live"].get("tooltip"))]
            for k, v in p["panel"].items():
                if k in ("location", "ip") and v == "Checking…" or (k == "ip" and p["panel"]["location"] == "Checking…"):
                    stale += k == "location"
                    continue
                pairs.append((f"panel.{k}", c.get(k), v))
            for field, a, b in pairs:
                clock_ticked_between_reads = (field == "panel.line" and isinstance(a, str) and isinstance(b, str)
                                              and a.split("·")[0] == b.split("·")[0])
                if clock_ticked_between_reads:
                    continue
                if a != b:
                    diffs += 1
                    print(f"sample {samples}: {field} differs (core {'set' if a else 'empty'}, python {'set' if b else 'empty'})")
            time.sleep(every)
    finally:
        core.terminate()
        core.wait(timeout=5)
        import shutil
        shutil.rmtree(make_vpn.TMP, ignore_errors=True)
    print(f"{samples} samples, kinds seen {sorted(kinds)}, {diffs} differences; "
          f"{stale} samples where the panel would look the exit up again (core shows the saved one)")
    if diffs == 0:
        import shutil
        shutil.rmtree(d, ignore_errors=True)
    else:
        print(f"core log: {d / 'core.log'}")
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main())
