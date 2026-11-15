#!/usr/bin/env python3
import importlib
import json
import random
import sys
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
SHELL = HERE.parents[2] / "mars-legacy"
sys.path.insert(0, str(SHELL))
warnings.simplefilter("ignore")

setup = importlib.import_module("mars_shell.panels.setup")

NOW = [1_794_600_000.0]
setup.time = SimpleNamespace(time=lambda: NOW[0])
NOTES = []
setup.notify = lambda summary, body: NOTES.append([summary, body])


class Label:
    def __init__(self, label=""):
        self.label = label

    def set_label(self, s):
        self.label = s


class Loader:
    def reset(self):
        pass

    def finish(self, ok):
        pass

    def add_css_class(self, c):
        pass

    def remove_css_class(self, c):
        pass


def stand_in():
    s = SimpleNamespace(shown=False, timers=[], once_fns=[], loader=Loader(), title=Label("Refreshing your setup"),
                        text=Label(), clock=Label())
    s.started = NOW[0]
    s.dismissed = False
    s.state = "idle"
    for name in ("on_command", "running", "finish", "on_show", "on_key", "dismiss", "tick", "elapsed"):
        setattr(s, name, getattr(setup.SetupPanel, name).__get__(s))
    s.ensure_built = lambda: None

    def show(args=()):
        reopening = s.shown
        s.shown = True
        if not reopening:
            s.on_show(list(args))

    def hide():
        if not s.shown:
            return
        s.shown = False
        s.timers.clear()
        s.once_fns.clear()

    def every(ms, fn):
        s.timers.append(("every", fn))

    def once(ms, fn):
        s.once_fns.append(fn)

    s.show, s.hide, s.every, s.once = show, hide, every, once
    return s


def view(s):
    return {"state": s.state, "title": s.title.label, "text": s.text.label, "clock": s.clock.label,
            "dismissed": s.dismissed, "shown": s.shown, "started": s.started}


R = random.Random(20261114)
TEXTS = ["Checking what changed", "Building PKGS from the AUR. Your password comes after.",
         "Linking configs and restarting what changed", "Finishing the builds", "Reloading Hyprland"]


def events(n):
    epoch = NOW[0]
    for _ in range(n):
        r = R.random()
        if r < 0.05:
            epoch = NOW[0] + R.choice([0.4, 0.6, 3])
        k = R.random()
        e_text = repr(epoch) if R.random() < 0.9 else R.choice(["x", "", "1e9", str(int(epoch)), f"{epoch + 0.5}"])
        if k < 0.30:
            yield ["msg", "step", e_text, *R.choice(TEXTS).split(" ")]
        elif k < 0.36:
            yield ["msg", "pause", e_text]
        elif k < 0.44:
            yield ["msg", "done", e_text]
        elif k < 0.50:
            yield ["msg", "problems", e_text]
        elif k < 0.52:
            yield ["msg", R.choice(["stepp", "open", "close"]), e_text, "x"]
        elif k < 0.54:
            yield ["msg", "step"]
        elif k < 0.59:
            yield ["open"]
        elif k < 0.65:
            yield ["key", "Escape"]
        elif k < 0.70:
            yield ["key", R.choice(["Return", "KP_Enter", "space", "a"])]
        elif k < 0.90:
            yield ["wait", R.choice([1, 1, 1, 7, 55, 61, 0.3])]
        else:
            yield ["fire"]


def main():
    n = 0
    with open(HERE / "setup.jsonl", "w", encoding="utf-8") as f:
        for run in range(60):
            NOW[0] = 1_794_600_000.0 + run * 10_000
            s = stand_in()
            f.write(json.dumps({"run": run, "now": NOW[0], "after": view(s)}) + "\n")
            for ev in events(R.randrange(10, 40)):
                NOTES.clear()
                if ev[0] == "msg":
                    s.on_command(ev[1:])
                elif ev[0] == "open":
                    s.show([])
                elif ev[0] == "key":
                    if s.shown:
                        s.on_key(ev[1], 0)
                elif ev[0] == "wait":
                    steps = int(ev[1]) if ev[1] >= 1 else 0
                    for _ in range(steps):
                        NOW[0] += 1
                        for kind, fn in list(s.timers):
                            fn()
                    NOW[0] += ev[1] - steps
                elif ev[0] == "fire":
                    if s.once_fns:
                        s.once_fns.pop(0)()
                f.write(json.dumps({"event": ev, "now": NOW[0], "after": view(s), "notes": list(NOTES)}) + "\n")
                n += 1
    print(f"{n} events -> {HERE / 'setup.jsonl'}")


if __name__ == "__main__":
    main()
