#!/usr/bin/env python3
import importlib
import json
import os
import subprocess
import sys
import tempfile
import time
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHELL = HERE.parents[2] / "mars-legacy"
TMP = Path(tempfile.mkdtemp())
NOW = 1_795_000_000.0
os.environ.update({"XDG_STATE_HOME": str(TMP / "state"), "HOME": "/usr", "LC_ALL": "C", "TZ": "Europe/Berlin",
                   "SHELL": "/usr/bin/zsh", "TERMINAL": "ghostty"})
time.tzset()
sys.path.insert(0, str(SHELL))
warnings.simplefilter("ignore")

hypr = importlib.import_module("mars_shell.shared.hypr")
LAUNCHER = "mars_shell.panels.launcher"
calc, extras, shortcuts, timers = (importlib.import_module(f"{LAUNCHER}.{name}")
                                   for name in ("calc", "extras", "shortcuts", "timers"))
BINDS = [
    {"modmask": 64, "key": "Q", "keycode": 0, "description": "Close window", "has_description": True},
    {"modmask": 65, "key": "S", "keycode": 0, "description": "Take a screenshot of a region", "has_description": True},
    {"modmask": 64, "key": "", "keycode": 10, "description": "Go to workspace 1", "has_description": True},
    {"modmask": 64, "key": "left", "keycode": 0, "description": "Move focus left", "has_description": True},
    {"modmask": 64, "key": "H", "keycode": 0, "description": "Move focus left", "has_description": True},
    {"modmask": 12, "key": "Delete", "keycode": 0, "description": "Power menu", "has_description": True},
    {"modmask": 0, "key": "XF86AudioMute", "keycode": 0, "description": "Mute", "has_description": True},
]
STEPS = []
out = [{"fn": "world", "in": {"binds": BINDS, "now": NOW, "shell": os.environ["SHELL"]}, "out": None}]


def case(fn, inp, result):
    out.append({"fn": fn, "in": inp, "out": result})


def step(verb, args):
    STEPS.append({"do": verb, "args": args})


def launch(*argv, app=False):
    if argv[0] == "xdg-open":
        step("spawn.open", {"uri": argv[1]})
    elif argv[0] == os.environ["TERMINAL"] and argv[1] == "-e":
        step("spawn.cmd", {"argv": list(argv[2:]), "terminal": True})
    else:
        step("spawn.cmd", {"argv": list(argv), "app": app})
    return True


def recorded(fn):
    STEPS.clear()
    if fn is None:
        return None
    fn()
    return {"steps": list(STEPS)}


extras.launch = launch
extras.copy = calc.copy = lambda text: step("clipboard.copy", {"text": text})
hypr.query = lambda what: BINDS if what == "binds" else None
shortcuts.threading = type("Th", (), {"Timer": staticmethod(
    lambda after, fn, args: type("T", (), {"start": lambda self: fn(*args)})())})
hypr.eval = lambda lua: step("hypr.run_binding", {"keys": json.loads(lua[len("mars_run_binding("):-1])})


def acts(results):
    return [{"key": r.key, "act": recorded(r.run), "alt": recorded(r.alt) if r.alt else None} for r in results]


for t in ["?how to boil eggs", "?C++ & rust/go: 100% fun?", "?ünïcødé ~_.-", ":sh ls -la", ":sh echo 'hi' | wc -c",
          "#88c0d0", "abc", "rgb(10, 20, 30)", "RGBA(300,0,0,0.5)", "right arrow", "degree", "euro",
          "nothing matches xyz", "a+b c&d"]:
    for others in (0, 3):
        case("extras", [t, others], acts(extras.results(t, t.lower().split(), others)))

for t in ["2+2", "2^10", "1/3", "15% of 80", "10**20", "2**200", "=7"]:
    case("calc", t, acts(calc.results(t)))

loaded = shortcuts.load()
for t in ["close window", "screenshot", "move focus left", "shortcuts", "workspace 1", "power menu", "mute key"]:
    case("shortcuts", t, acts(shortcuts.match(loaded, t.lower().split())))

timers.start = lambda w: step("launcher.set_timer", {"kind": w.kind, "label": w.label, "length": w.length, "due": w.due})
time.time = lambda: NOW
for t in ["tea 10m", "timer 25", "call judy at 5", "dentist tomorrow 9am", "alarm 7", "remind me in 2 hours"]:
    case("timer_new", t, acts(timers.results(t)))

ARMED = []
timers.subprocess = type("S", (), {"run": staticmethod(
    lambda argv, **_: (ARMED.append(argv), subprocess.CompletedProcess(argv, 0, "", ""))[1])})
timers.ROOT = "/home/u/stow/src/mars-legacy"
ENTRIES = [
    {"id": "19a1", "due": NOW + 600.4, "kind": "timer", "label": "", "length": 600, "set": NOW},
    {"id": "19a2", "due": NOW + 3600, "kind": "reminder", "label": "call judy", "length": 0, "set": NOW},
    {"id": "19a3", "due": NOW - 5000, "kind": "alarm", "label": "", "length": 0, "set": NOW - 9000},
    {"id": "19a4", "due": NOW + 0.2, "kind": "timer", "label": "pasta", "length": 90, "set": NOW - 89.8},
    {"id": "19a5", "due": NOW + 86400 * 3 + 7, "kind": "reminder", "label": "", "length": 0, "set": NOW},
]
for e in ENTRIES:
    ARMED.clear()
    timers.arm(e)
    argv = ARMED[0]
    case("arm", [e, NOW], argv[:argv.index("--") + 1])

SHOWN = []
timers.subprocess = type("S", (), {"Popen": staticmethod(lambda *a, **k: None), "DEVNULL": subprocess.DEVNULL})
timers.os = type("O", (), {"execvp": staticmethod(lambda prog, argv: SHOWN.append(argv[4:7]))})
for e in ENTRIES:
    for late_by in (0, 30, 61, 4000):
        (TMP / "state").mkdir(exist_ok=True)
        timers.STATE.parent.mkdir(parents=True, exist_ok=True)
        timers.STATE.write_text(json.dumps([e]))
        at = e["due"] + late_by
        time.time = lambda at=at: at
        SHOWN.clear()
        timers.ring(e["id"])
        case("ring", [e, at], SHOWN[0])

timers.subprocess = subprocess
timers.arm = lambda entry: True
for when_ in [{"due": NOW + 600, "kind": "timer", "label": "", "length": 600},
              {"due": NOW + 7200, "kind": "reminder", "label": "dentist", "length": 0},
              {"due": NOW + 300, "kind": "alarm", "label": "", "length": 0}]:
    for later in (0, 12.5):
        time.time = lambda later=later: NOW + later
        entry = timers.add(timers.When(**when_))
        case("add", [when_, NOW + later], entry)

target = HERE / "launcher_act.jsonl"
with open(target, "w", encoding="utf-8") as f:
    for c in out:
        f.write(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n")
print(f"{len(out) - 1} cases -> {target}", file=sys.stderr)
