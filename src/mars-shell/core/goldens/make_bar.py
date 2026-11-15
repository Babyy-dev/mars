#!/usr/bin/env python3
"""Goldens for `hypr.bar/CONNECTOR` from today's bar (INTERFACE.md 7.1).

    python3 -I goldens/make_bar.py      (from core/; writes goldens/bar.jsonl)

Runs the real `BarPanel.read_workspaces` (panels/bar/panel.py) on recorded-shape Hyprland
answers, with a stand-in `self` whose bars record what `Workspaces.set()` is given, and
writes {"workspaces": [...], "monitors": [...], "bars": {CONNECTOR: {"slots": [[id, label,
empty], ...], "active": id or null}}} per case. Monitors without a bar entry are what Python
leaves untouched (no such monitor). The module imports GTK (no display is opened).
"""

import importlib
import json
import random
import sys
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

panel = importlib.import_module("mars_shell.panels.bar.panel")

rng = random.Random(20261114)


class Recorder:
    def __init__(self):
        self.got = None

    def set(self, slots, active):
        self.got = {"slots": [list(s) for s in slots], "active": active}


class FakeBar:
    def __init__(self, connector):
        self.connector = connector
        self.workspaces = Recorder()


class FakePanel:
    def __init__(self, connectors):
        self.bars = {c: FakeBar(c) for c in connectors}


def run(workspaces, monitors, connectors):
    answers = {"workspaces": workspaces, "monitors": monitors}
    panel.hypr.query = lambda what: answers[what]
    fake = FakePanel(connectors)
    panel.BarPanel.read_workspaces(fake)
    return {c: b.workspaces.got for c, b in fake.bars.items() if b.workspaces.got is not None}


def ws(i, mon, windows):
    return {"id": i, "name": str(i) if i > 0 else f"special:{-i}", "monitor": mon, "windows": windows}


def mon(name, active):
    return {"name": name, "focused": False, "activeWorkspace": {"id": active, "name": str(active)}}


cases = []
HAND = [
    ([ws(2, "eDP-1", 1), ws(3, "eDP-1", 1)], [mon("eDP-1", 3)], ["eDP-1"]),
    ([ws(1, "eDP-1", 0), ws(4, "HDMI-A-1", 2), ws(6, "HDMI-A-1", 1)], [mon("eDP-1", 1), mon("HDMI-A-1", 4)], ["eDP-1", "HDMI-A-1"]),
    ([ws(-98, "eDP-1", 1), ws(2, "eDP-1", 0)], [mon("eDP-1", 2)], ["eDP-1"]),
    ([{"name": "special:x", "monitor": "eDP-1", "windows": 0}, ws(7, "eDP-1", 3)], [mon("eDP-1", 7)], ["eDP-1"]),
    ([ws(12, "eDP-1", 1)], [mon("eDP-1", 12)], ["eDP-1"]),
    ([], [mon("eDP-1", 1)], ["eDP-1"]),
    ([ws(1, "eDP-1", 0)], [mon("eDP-1", -98)], ["eDP-1"]),
    ([ws(1, "eDP-1", 1)], [mon("eDP-1", 1)], ["eDP-1", "DP-3"]),
]
for w, m, c in HAND:
    cases.append({"workspaces": w, "monitors": m, "bars": run(w, m, c)})
NAMES = ["eDP-1", "HDMI-A-1", "DP-2"]
for _ in range(400):
    names = NAMES[: rng.randint(1, 3)]
    w = []
    for i in rng.sample(list(range(1, 14)) + [-98, -97], rng.randint(0, 9)):
        w.append(ws(i, rng.choice(names), rng.choice([0, 0, 1, 2, 5])))
    m = [mon(n, rng.choice([x["id"] for x in w if x["monitor"] == n] or [1]) if rng.random() < 0.9 else rng.choice([1, 3, 11, -98]))
         for n in names]
    connectors = names + (["DP-9"] if rng.random() < 0.1 else [])
    cases.append({"workspaces": w, "monitors": m, "bars": run(w, m, connectors)})

target = HERE / "bar.jsonl"
with open(target, "w") as f:
    for c in cases:
        f.write(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n")
print(f"{len(cases)} cases -> {target}", file=sys.stderr)
