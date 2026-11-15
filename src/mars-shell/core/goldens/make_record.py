#!/usr/bin/env python3
import importlib
import json
import os
import subprocess
import sys
import tempfile
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
SHELL = HERE.parents[2] / "mars-legacy"
TMP = Path(tempfile.mkdtemp())
sys.path.insert(0, str(SHELL))
warnings.simplefilter("ignore")

sources = importlib.import_module("mars_shell.panels.bar.sources")
bar_panel = importlib.import_module("mars_shell.panels.bar.panel")

sources.RECORDING_PID = TMP / "wf-recorder.pid"
sources.RECORDING_START = TMP / "wf-recorder.start"
NOW = [0.0]
sources.time = SimpleNamespace(time=lambda: NOW[0])
timers = {}
sources.GLib = SimpleNamespace(timeout_add=lambda ms, fn: timers.setdefault(len(timers) + 1, fn) and len(timers),
                               source_remove=lambda t: timers.pop(t, None), idle_add=lambda fn: fn(),
                               SOURCE_CONTINUE=True, SOURCE_REMOVE=False)

dead = subprocess.Popen(["true"])
dead.wait()
PIDS = {"self": os.getpid(), "dead": dead.pid}


class Label:
    def __init__(self):
        self.label, self.classes, self.reveal = None, set(), None

    def set_label(self, s):
        self.label = s

    def add_css_class(self, c):
        self.classes.add(c)

    def remove_css_class(self, c):
        self.classes.discard(c)

    def set_reveal_child(self, on):
        self.reveal = on


def shown(rec):
    bar = SimpleNamespace(recording=Label(), rec_time=Label(), rec_glyph=Label())
    me = SimpleNamespace(rec=rec, each=lambda only: [bar])
    bar_panel.BarPanel.refresh_recording(me)
    return {"on": bar.recording.reveal, "text": bar.rec_time.label, "beat": "beat" in bar.rec_glyph.classes,
            "ticking": bool(rec.timer)}


def write(path, text):
    if text is None:
        path.unlink(missing_ok=True)
    else:
        path.write_bytes(text.encode("utf-8", "surrogateescape"))


def main():
    pids = [None, "", "  ", "self", "self\n", " self 99", "dead", "0", "-0", "+self", "1_0", "abc", "self.0", "99999999999"]
    starts = [None, "", "1794600000", "1794600000.75\n", "1794600003.5 extra", "0", "0.0", "1794600100", "1e9",
              "-5", "nan_", "1_794_600_000"]
    nows = [1794600000.0, 1794600000.5, 1794600061.999, 1794603661.0, 1794599990.0]
    n = 0
    with open(HERE / "record.jsonl", "w", encoding="utf-8") as f:
        for pid in pids:
            for start in starts:
                for now in nows:
                    text = None if pid is None else pid.replace("self", str(PIDS["self"])).replace("dead", str(PIDS["dead"]))
                    write(sources.RECORDING_PID, text)
                    write(sources.RECORDING_START, start)
                    NOW[0] = now
                    timers.clear()
                    try:
                        rec = sources.Recording(lambda: None)
                        out = shown(rec)
                    except (OverflowError, ValueError) as e:
                        out = {"raises": type(e).__name__}
                    f.write(json.dumps({"pid": pid, "start": start, "now": now, **out}) + "\n")
                    n += 1
        write(sources.RECORDING_PID, None)
        write(sources.RECORDING_START, None)
        NOW[0] = 1794600000.0
        timers.clear()
        rec = sources.Recording(lambda: None)
        steps = [("start", 0.2), ("tick", 1.0), ("tick", 1.0), ("tick", 58.5), ("die", 0.3), ("tick", 1.0)]
        for what, dt in steps:
            NOW[0] += dt
            if what == "start":
                write(sources.RECORDING_PID, str(PIDS["self"]))
                write(sources.RECORDING_START, "1794600000.1")
                rec.changed()
            elif what == "die":
                write(sources.RECORDING_PID, str(PIDS["dead"]))
            if what in ("tick", "die") and rec.timer:
                if not timers[rec.timer]():
                    timers.pop(rec.timer, None)
            f.write(json.dumps({"run": what, "now": NOW[0], **shown(rec)}) + "\n")
            n += 1
    print(f"{n} cases -> {HERE / 'record.jsonl'}")


if __name__ == "__main__":
    main()
