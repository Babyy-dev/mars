#!/usr/bin/env python3
import json
import os
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")

import warnings
warnings.simplefilter("ignore")
from gi.repository import GLib

from mars_shell.panels.inbox import bar, client

client.SHOW_DEMO = True


def ctl(d, *args):
    out = subprocess.run([str(BIN / "mars-core-ctl"), "--dir", str(d), *args], capture_output=True, text=True, timeout=5)
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip())
    return json.loads(out.stdout)


def spin(secs):
    ctx = GLib.MainContext.default()
    end = time.monotonic() + secs
    while time.monotonic() < end:
        ctx.iteration(False)
        time.sleep(0.01)


def main():
    secs = float(sys.argv[1]) if len(sys.argv) > 1 else 20
    every = float(sys.argv[2]) if len(sys.argv) > 2 else 2
    services = client.Services()
    d = Path(tempfile.mkdtemp(prefix="mars-inbox-cmp-"))
    log = open(d / "core.log", "w")
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "test", "--dir", str(d), "--modules", "inbox", "--observe"],
                            stdin=subprocess.DEVNULL, stdout=log, stderr=log)
    samples = diffs = 0
    try:
        spin(1.5)
        end = time.monotonic() + secs
        while time.monotonic() < end:
            spin(every)
            rows = ctl(d, "snap", "inbox.services")
            icon = ctl(d, "snap", "inbox.bar")
            on, unread, state, tooltip = bar.Feed.view(SimpleNamespace(services=services))
            samples += 1
            py = {s.name: s for s in services.list}
            if [r["name"] for r in rows] != [s.name for s in services.list]:
                diffs += 1
                print(f"sample {samples}: services differ (core {len(rows)}, python {len(py)})")
            for r in rows:
                s = py.get(r["name"])
                if s is None:
                    continue
                for field, a, b in (("state", r["state"], s.state), ("unread", r["unread"], s.unread),
                                    ("pairing_code", r["pairing_code"], s.pairing_code), ("account", r["account"], s.account)):
                    if a != b:
                        diffs += 1
                        print(f"sample {samples}: {r['name']}.{field} differs")
            for field, a, b in (("on", icon.get("on"), on), ("unread", icon.get("unread"), unread),
                                ("state", icon.get("state"), state), ("tooltip", icon.get("tooltip"), tooltip)):
                if a != b:
                    diffs += 1
                    print(f"sample {samples}: bar.{field} differs")
        print(f"{samples} samples, {len(services.list)} services "
              f"(states {sorted({s.state for s in services.list})}), {diffs} differences")
    finally:
        core.terminate()
        core.wait(timeout=5)
    if diffs == 0:
        import shutil
        shutil.rmtree(d, ignore_errors=True)
    else:
        print(f"core log: {d / 'core.log'}")
    return 1 if diffs else 0


if __name__ == "__main__":
    sys.exit(main())
