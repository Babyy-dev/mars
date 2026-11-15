#!/usr/bin/env python3

import importlib
import json
import random
import statistics
import sys
import time
import warnings
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "mars-legacy"))
warnings.simplefilter("ignore")
panel = importlib.import_module("mars_shell.panels.launcher.panel")
shortcuts = importlib.import_module("mars_shell.panels.launcher.shortcuts")
timers = importlib.import_module("mars_shell.panels.launcher.timers")
Apps = importlib.import_module("mars_shell.panels.launcher.apps").Apps
Projects = importlib.import_module("mars_shell.panels.launcher.projects").Projects
Settings = importlib.import_module("mars_shell.panels.launcher.settings").Settings

PHRASES = ["wifi off", "turn off the wifi", "bluetooth", "volume 30", "mute", "brightness 40", "dnd", "do not disturb",
           "restart", "lock", "power", "battery", "settings", "2*21", "15% of 80", "sqrt(2)", "tea 5m", "timer 25",
           "call mom at 5", "right arrow", "degree", "#88c0d0", "close window", "screenshot", "shortcuts",
           "code", "stow", "projects", "emoji", "clipboard"]

apps = Apps()
apps.refresh()
projects = Projects()
projects.refresh([w for w, *_ in apps.windows])
host = type("Host", (), {"panels": {}, "panel": staticmethod(lambda n: None)})()
s = Settings(host)
fake = type("Fake", (), {})()
fake.apps, fake.projects, fake.slow_results = apps, projects, []
fake.things = s.notifications() + s.session() + s.panels() + timers.things()
fake.shortcuts = shortcuts.load()
fake.show_results = lambda found, keep: None

def quantile(sorted_samples, fraction):
    return sorted_samples[min(len(sorted_samples) - 1, int(len(sorted_samples) * fraction))]


rng = random.Random(20261114)
names = sorted({e.name.lower() for e in apps.entries if e.name})
seqs = []
for _ in range(150):
    name = rng.choice(names)
    word = name if rng.random() < 0.4 else name.split()[0]
    seqs.append(word[:14])
for _ in range(50):
    seqs.append(rng.choice(PHRASES))
Path(sys.argv[1]).write_text(json.dumps(seqs, ensure_ascii=False))

runs = []
for _ in range(5):
    samples = []
    for word in seqs:
        for n in range(1, len(word) + 1):
            fake.text = word[:n]
            t0 = time.perf_counter_ns()
            panel.LauncherPanel.update(fake)
            samples.append((time.perf_counter_ns() - t0) / 1000)
    samples.sort()
    runs.append([quantile(samples, 0.5), quantile(samples, 0.95), quantile(samples, 0.99), samples[-1]])


def med(column):
    return statistics.median(run[column] for run in runs)


print(json.dumps({"case": f"Python pipeline, {len(seqs)} sequences, {len(samples)} keystrokes, {len(apps.entries)} apps",
                  "median_us": round(med(0), 1), "p95_us": round(med(1), 1), "p99_us": round(med(2), 1),
                  "worst_run_p95_us": round(max(r[1] for r in runs), 1), "worst_run_p99_us": round(max(r[2] for r in runs), 1),
                  "max_us": round(max(r[3] for r in runs), 1)}))
