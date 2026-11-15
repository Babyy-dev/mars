#!/usr/bin/env python3
"""Goldens for gesture.swipe's replay of Hyprland's workspace swipe, from today's Python
(INTERFACE.md 7.1).

    python3 -I goldens/make_swipe.py      (from core/; writes goldens/swipe.jsonl)

The bar's swipe.Track (panels/bar/swipe.py: Hyprland 0.57's 5-unit start, axis pick,
one-workspace cap, ends, direction lock, cancel ratio and fling speed) is fed made-up
swipes: a finger count, Hyprland's options (`j/getoption` answers, some unset), its
monitors and workspaces, and a run of libinput (dx, dy) updates. Each case: those, what
every update gave ([progress, toward] or null), and what the end gave (the workspace, or
null to stay; "inactive" when the swipe never started, so nothing is posted).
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

swipe = importlib.import_module("mars_shell.panels.bar.swipe")

R = random.Random(20261115)
KINDS = {"distance": "int", "invert": "bool", "create_new": "bool", "direction_lock": "bool",
         "direction_lock_threshold": "int", "cancel_ratio": "float", "min_speed_to_force": "int", "use_r": "bool"}


def run(c):
    opts = c["options"]
    swipe.option = lambda name, kind, default: opts.get(name.removeprefix("gestures:workspace_swipe_"), default)
    swipe.hypr.query = lambda what: c[what]
    t = swipe.Track(c["fingers"])
    moves = []
    for dx, dy in c["updates"]:
        m = t.update(dx, dy)
        moves.append(list(m) if m is not None else None)
    return {"moves": moves, "end": t.end() if t.active else "inactive"}


def random_options():
    o = {}
    for name, kind in KINDS.items():
        if R.random() < 0.5:
            continue
        o[name] = {"int": lambda: R.choice([0, 1, 10, 150, 300, 400, 1000]) if name == "distance" else R.choice([0, 5, 10, 30, 80]),
                   "bool": lambda: R.random() < 0.5,
                   "float": lambda: R.choice([0.0, 0.3, 0.5, 0.7, 1.0])}[kind]()
    return o


def random_world():
    names = ["eDP-1", "HDMI-A-1"][: R.randint(1, 2)]
    ids = R.sample(list(range(1, 11)), R.randint(1, 6))
    wss = [{"id": i, "monitor": R.choice(names), "windows": R.choice([0, 0, 1, 3])} for i in ids]
    if R.random() < 0.3:
        wss.append({"id": -98, "monitor": names[0], "windows": 1})
    focused = R.choice(names)
    mine = [w["id"] for w in wss if w["monitor"] == focused and w["id"] > 0]
    active = R.choice(mine) if mine and R.random() < 0.95 else R.choice([7, -98])
    mons = [{"name": n, "focused": n == focused and R.random() < 0.97, "activeWorkspace": {"id": active if n == focused else 1}}
            for n in names]
    return mons, wss


def random_updates():
    return [[round(dx, 2), round(dy, 2)] for dx, dy in random_moves()]


def random_moves():
    style = R.random()
    n = R.randint(0, 60)
    if style < 0.15:
        return [[R.uniform(-3, 3), R.uniform(-3, 3)] for _ in range(n)]
    if style < 0.3:
        return [[R.uniform(-1, 1), R.uniform(-12, 12)] for _ in range(n)]
    sign = R.choice([-1, 1])
    out = []
    speed = R.choice([0.5, 2, 8, 25, 60])
    for i in range(n):
        if R.random() < 0.1:
            sign = -sign
        out.append([sign * R.uniform(0.3, 1.0) * speed, R.uniform(-1, 1)])
    return out


def main():
    cases = []
    base_mons = [{"name": "eDP-1", "focused": True, "activeWorkspace": {"id": 2}}]
    base_ws = [{"id": 1, "monitor": "eDP-1", "windows": 1}, {"id": 2, "monitor": "eDP-1", "windows": 2},
               {"id": 3, "monitor": "eDP-1", "windows": 0}]
    hand = [
        (3, {}, [[-2, 0]] * 3),
        (3, {}, [[-4, 0], [-4, 0]] + [[-20, 0]] * 10),
        (3, {}, [[4, 0], [4, 0]] + [[20, 0]] * 30),
        (3, {}, [[0, 6], [3, 0]]),
        (4, {}, [[-30, 0]] * 5),
        (3, {"distance": 400, "cancel_ratio": 0.3}, [[-6, 0]] + [[-50, 1]] * 3),
        (3, {"direction_lock": False}, [[-6, 0], [-30, 0], [60, 0], [60, 0]]),
        (3, {"create_new": False}, [[6, 0]] + [[30, 0]] * 8),
    ]
    for fingers, opts, ups in hand:
        cases.append({"fingers": fingers, "options": opts, "monitors": base_mons, "workspaces": base_ws, "updates": ups})
    for _ in range(1000):
        mons, wss = random_world()
        cases.append({"fingers": R.choice([3, 3, 3, 3, 2, 4]), "options": random_options(), "monitors": mons,
                      "workspaces": wss, "updates": random_updates()})
    target = HERE / "swipe.jsonl"
    with open(target, "w") as f:
        for c in cases:
            c["out"] = run(c)
            f.write(json.dumps(c, separators=(",", ":")) + "\n")
    print(f"{len(cases)} cases -> {target}", file=sys.stderr)


if __name__ == "__main__":
    main()
