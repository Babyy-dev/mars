#!/usr/bin/env python3
import datetime as dt
import hashlib
import importlib
import json
import select
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")

events = importlib.import_module("mars_shell.panels.calendar.events")


def h(s):
    return hashlib.sha256(s.encode()).hexdigest()[:8]


class Conn:
    def __init__(self, path):
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.s.connect(str(path))
        self.buf = b""
        self.send({"t": "hello", "proto": 1, "role": "ctl"})

    def send(self, m):
        self.s.sendall(json.dumps(m).encode() + b"\n")

    def line(self, timeout):
        while b"\n" not in self.buf:
            ready, _, _ = select.select([self.s], [], [], timeout)
            if not ready:
                return None
            chunk = self.s.recv(1 << 20)
            if not chunk:
                return None
            self.buf += chunk
        line, self.buf = self.buf.split(b"\n", 1)
        return json.loads(line)

    def snap(self, topic, timeout=10):
        self.send({"t": "sub", "id": topic, "topics": [topic]})
        value, end = None, time.monotonic() + timeout
        while time.monotonic() < end:
            m = self.line(0.5)
            if m is None:
                if value:
                    return value
                continue
            if m.get("topic") != topic:
                continue
            if m["t"] == "snap":
                value = m["data"]
            elif m["t"] == "set" and isinstance(value, dict):
                value.update(m["data"])
            elif m["t"] == "list":
                for op in m["ops"]:
                    if op["op"] == "reset":
                        value = op["rows"]
                    elif op["op"] == "insert":
                        value[op["at"]:op["at"]] = op["rows"]
                    elif op["op"] == "remove":
                        del value[op["at"]:op["at"] + op["n"]]
                    elif op["op"] == "update":
                        value[op["at"]].update(op["set"])
                    elif op["op"] == "move":
                        value.insert(op["to"], value.pop(op["from"]))
        return value or []


def main():
    d = Path(tempfile.mkdtemp(prefix="mars-cal-cmp-"))
    log = open(d / "core.log", "w")
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "test", "--dir", str(d), "--modules", "calendar", "--observe"],
                            stdin=subprocess.DEVNULL, stdout=log, stderr=log)
    try:
        for _ in range(100):
            if (d / "core.sock").exists():
                break
            time.sleep(0.05)
        c = Conn(d / "core.sock")
        for _ in range(100):
            st = c.snap("calendar", timeout=1)
            if st and st.get("loading") is False:
                break
        days = events.gather(fetch=False)
        today = dt.date.today()
        lo = (today.replace(day=1) - dt.timedelta(days=31 * events.BACK_MONTHS)).replace(day=1)
        hi = today + dt.timedelta(days=events.AHEAD_DAYS)
        core_days = {}
        start = lo
        while start <= hi:
            stop = min(hi, start + dt.timedelta(days=61))
            for r in c.snap(f"calendar.events/{start}/{stop}"):
                if r["kind"] == "event":
                    core_days.setdefault(r["day"], []).append(r)
            start = stop + dt.timedelta(days=1)
        bad = n = 0
        for day in sorted(set(core_days) | {x.isoformat() for x in days}):
            py = [[e.key, round(e.start.timestamp() * 1000), round(e.end.timestamp() * 1000), e.all_day, e.color, bool(e.link)]
                  for e in days.get(dt.date.fromisoformat(day), [])]
            co = [[r["key"], r["start"], r["end"], r["all_day"], r["color"], r.get("link") is not None] for r in core_days.get(day, [])]
            n += len(py)
            if py != co:
                bad += 1
                print(f"{day}: python {[h(x[0]) for x in py]} core {[h(x[0]) for x in co]}")
        print(f"{len(days)} days, {n} day entries from the Python; {bad} days differ")
        return bad
    finally:
        core.terminate()
        core.wait(timeout=5)
        shutil.rmtree(d, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(1 if main() else 0)
