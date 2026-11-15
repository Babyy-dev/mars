#!/usr/bin/env python3
"""Goldens for the power daemon's acting half, from today's Python (INTERFACE.md 7.1).

    python3 -I goldens/make_power_daemon.py   (from core/; writes goldens/power_daemon.jsonl)

The real panels/power/daemon.py Daemon runs over a fake sysfs tree and state dir in a temp
dir (system.py's and daemon.py's paths repointed, as make_power.py does), with its clocks
(monotonic, boottime, wall, date) frozen and moved by the steps, and its effects recorded
as well as done to the fake tree: sysfs writes (the profile, the limit), state saves,
history and health lines, trims, notifications, OSD calls, programs run (brightnessctl,
answered from the scenario). The input boost is a no-op stand-in. Each step is one turn of
its run loop: files change, time passes (sleeps make the boot clock run ahead), a power
uevent or a profile notification, then woke(), a tick if due, the profile check.

Logged messages aren't compared (their OSError text is Python's).
"""

import json
import random
import shutil
import sys
import tempfile
import warnings
from datetime import date
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")
TMP = Path(tempfile.mkdtemp())
ROOT, STATE = TMP / "root", TMP / "state"

import os
import time

os.environ["TZ"] = "Europe/Berlin"
time.tzset()

from mars_shell.panels.power import daemon, system

CLOCK = {"mono": 5000.0, "boot": 9000.0, "wall": 1_794_600_000.0}


class FakeDate(date):
    @classmethod
    def today(cls):
        return date.fromtimestamp(CLOCK["wall"])


fake_time = SimpleNamespace(monotonic=lambda: CLOCK["mono"], time=lambda: CLOCK["wall"],
                            clock_gettime=lambda _c: CLOCK["boot"], CLOCK_BOOTTIME=7, sleep=lambda s: None)
for mod in (system, daemon):
    mod.time = fake_time
    mod.date = FakeDate
for mod in (system, daemon):
    for name, rel in (("PROFILE", "sys/firmware/acpi/platform_profile"),
                      ("PROFILE_CHOICES", "sys/firmware/acpi/platform_profile_choices"),
                      ("POWER_SUPPLY", "sys/class/power_supply"), ("TYPEC", "sys/class/typec"),
                      ("FIRMWARE", "sys/class/firmware-attributes/samsung-galaxybook/attributes"),
                      ("CPUS", "sys/devices/system/cpu"),
                      ("DEEP_SLEEP", "sys/devices/system/cpu/cpuidle/low_power_idle_system_residency_us"),
                      ("HWMON", "sys/class/hwmon")):
        if hasattr(mod, name):
            setattr(mod, name, ROOT / rel)
    for name, f in (("STATE_DIR", None), ("STATE", "power.json"), ("HISTORY", "power-history.jsonl"),
                    ("HEALTH_LOG", "power-health.jsonl")):
        if hasattr(mod, name):
            setattr(mod, name, STATE / f if f else STATE)

EFFECTS = []
SCREEN = ["intel_backlight,backlight,30000,60%,50000"]
PANEL = [False]


def rel(p):
    return str(Path(p).relative_to(ROOT))


real_write, real_save, real_append, real_trim = system.write, system.save_state, system.append_jsonl, system.trim_history


def write(path, value):
    EFFECTS.append(["write", rel(path), str(value)])
    real_write(path, value)


def save_state(**changes):
    EFFECTS.append(["save", changes])
    real_save(**changes)


def append_jsonl(path, entry):
    EFFECTS.append(["append", Path(path).name, entry])
    real_append(path, entry)


def trim_history():
    EFFECTS.append(["trim"])
    real_trim()


for mod in (system, daemon):
    mod.write, mod.save_state, mod.append_jsonl, mod.trim_history = write, save_state, append_jsonl, trim_history
daemon.notify = lambda title, body, icon, urgency="normal", tag="mars-power": EFFECTS.append(
    ["notify", title, body, icon, urgency, tag])
daemon.osd = lambda profile: EFFECTS.append(["osd", profile])
daemon.quiet = lambda cmd: (EFFECTS.append(["run", cmd]),
                            SimpleNamespace(stdout=SCREEN[0] if "-m" in cmd else ""))[1]
daemon.panel_open = lambda: PANEL[0]
daemon.log = lambda msg: None
R = random.Random(20261114)


def battery(b):
    files = {}
    u = ["POWER_SUPPLY_NAME=BAT1", f"POWER_SUPPLY_STATUS={b['status']}", f"POWER_SUPPLY_CAPACITY={b['capacity']}",
         f"POWER_SUPPLY_CHARGE_NOW={b['now']}", f"POWER_SUPPLY_CHARGE_FULL={b['full']}",
         f"POWER_SUPPLY_CHARGE_FULL_DESIGN=4023000", f"POWER_SUPPLY_CURRENT_NOW={b['current']}",
         "POWER_SUPPLY_VOLTAGE_NOW=15200000", "POWER_SUPPLY_CYCLE_COUNT=562"]
    if b.get("threshold") is not None:
        u.append(f"POWER_SUPPLY_CHARGE_CONTROL_END_THRESHOLD={b['threshold']}")
    files["sys/class/power_supply/BAT1/uevent"] = "\n".join(u) + "\n"
    files["sys/class/power_supply/BAT1/capacity"] = f"{b['capacity']}\n"
    return files


def build(files, state, health):
    for d in (ROOT, STATE):
        shutil.rmtree(d, ignore_errors=True)
        d.mkdir(parents=True)
    for d in ("sys/class/power_supply", "sys/class/typec", "sys/class/hwmon"):
        (ROOT / d).mkdir(parents=True)
    apply(files)
    if state is not None:
        (STATE / "power.json").write_text(json.dumps(state))
    if health:
        (STATE / "power-health.jsonl").write_text("".join(json.dumps(h) + "\n" for h in health))


def apply(files):
    for r, text in files.items():
        p = ROOT / r
        p.parent.mkdir(parents=True, exist_ok=True)
        if isinstance(text, dict):
            if "text" in text:
                p.chmod(0o644) if p.exists() else None
                p.write_text(text["text"])
            p.chmod(text["mode"])
        elif text is None:
            p.unlink(missing_ok=True)
        else:
            if p.exists():
                p.chmod(0o644)
            p.write_text(text)


def daemon_view(d):
    return {"ac": d.ac, "forced": list(d.forced) if d.forced else None, "due": d.due, "resumed": d.resumed,
            "last_sample": d.last_sample, "health_day": d.health_day, "saver_fired": d.saver_fired,
            "critical_fired": d.critical_fired, "plugged_at": d.plugged_at, "charger_checked": d.charger_checked,
            "drain_since": d.drain_since, "keepup_warned": d.keepup_warned,
            "pending": [d.pending_sleep[1], d.pending_sleep[2], d.pending_sleep[3]] if d.pending_sleep else None,
            "snapshot": d.snapshot is not None}


def scenario(k, out):
    CLOCK.update(mono=5000.0 + R.randrange(100), boot=9000.0, wall=1_794_600_000.0 + R.randrange(0, 40 * 86400))
    ac = R.random() < 0.5
    b = {"status": R.choice(["Discharging", "Charging", "Not charging", "Full"]), "capacity": R.choice([8, 15, 22, 50, 79, 80, 90]),
         "full": 3_300_000, "current": R.choice([0, 900_000, 2_000_000]), "threshold": R.choice([80, 85, 100, None])}
    b["now"] = b["full"] * b["capacity"] // 100
    base = {"sys/firmware/acpi/platform_profile": R.choice(["balanced", "performance", "quiet", "low-power"]) + "\n",
            "sys/firmware/acpi/platform_profile_choices": R.choice(["low-power quiet balanced performance\n",
                                                                    "low-power balanced performance\n"]),
            "sys/class/power_supply/ADP1/type": "Mains\n", "sys/class/power_supply/ADP1/online": ("1" if ac else "0") + "\n",
            "sys/devices/system/cpu/cpuidle/low_power_idle_system_residency_us": "1000000\n"}
    if b["threshold"] is not None and R.random() < 0.85:
        base["sys/class/power_supply/BAT1/charge_control_end_threshold"] = f"{b['threshold']}\n"
    if R.random() < 0.6:
        base["sys/class/typec/port0/power_role"] = "source [sink]\n"
        base["sys/class/typec/port0/power_operation_mode"] = R.choice(["usb_power_delivery", "1.5A", "default"]) + "\n"
        base["sys/class/typec/port0-partner/x"] = "\n"
    state = {}
    if R.random() < 0.7:
        state["charge_limit"] = R.choice([80, 85, 100])
    if R.random() < 0.3:
        state["full_once"] = True
    if R.random() < 0.2:
        state["saver"] = True
    if R.random() < 0.5:
        state["profile"] = R.choice(["quiet", "balanced", "low-power", "cool"])
    health = [] if R.random() < 0.5 else [{"d": FakeDate.today().isoformat() if R.random() < 0.5 else "2026-01-01",
                                           "full": 3_300_000, "design": 4_023_000, "cycles": 500}]
    SCREEN[0] = R.choice(["intel_backlight,backlight,30000,60%,50000", "x,backlight,1,20%,5", "x,b,1,40%,5", "x,b,1,41%,5", "bad"])
    PANEL[0] = R.random() < 0.2
    files = dict(base)
    files.update(battery(b))
    build(files, state if state or R.random() < 0.8 else None, health)
    EFFECTS.clear()
    d = daemon.Daemon()
    d.boost = SimpleNamespace(rescan=lambda: None, set_rest=lambda p: None)
    d.start()
    last = system.read(system.PROFILE)
    out.append({"case": "start", "scenario": k, "files": dict(files), "state": dict(state), "health": health, "screen": SCREEN[0],
                "panel_open": PANEL[0], "clock": dict(CLOCK), "effects": list(EFFECTS), "daemon": daemon_view(d),
                "last": last})
    deep = 1_000_000
    for i in range(R.randrange(8, 25)):
        EFFECTS.clear()
        change = {}
        power = notified = False
        r = R.random()
        if r < 0.15:
            ac = not ac
            change["sys/class/power_supply/ADP1/online"] = ("1" if ac else "0") + "\n"
            if not ac and b["status"] != "Discharging" and R.random() < 0.7:
                b["status"] = "Discharging"
            power = True
        elif r < 0.35:
            b["capacity"] = R.choice([25, 26, 20, 10]) if R.random() < 0.2 else max(1, min(100, b["capacity"] + R.choice([-12, -6, -3, -1, 1, 3])))
            b["now"] = b["full"] * b["capacity"] // 100 + R.randrange(-20000, 20000)
            b["status"] = R.choice(["Discharging", "Discharging", "Charging", "Not charging", b["status"]])
            power = R.random() < 0.5
        elif r < 0.43:
            change["sys/firmware/acpi/platform_profile"] = R.choice(["quiet", "balanced", "performance", "low-power", "custom"]) + "\n"
            notified = True
        elif r < 0.47:
            if "sys/class/power_supply/BAT1/charge_control_end_threshold" in files:
                change["sys/class/power_supply/BAT1/charge_control_end_threshold"] = R.choice(
                    [{"text": "100\n", "mode": 0o444}, {"mode": 0o644}])
        elif r < 0.5:
            PANEL[0] = not PANEL[0]
        change.update(battery(b))
        dt = R.choice([0.5, 5.2, 10, 29, 31, 61, 125, 400])
        slept = 0.0
        if R.random() < 0.2:
            slept = R.choice([0.5, 30, 1000, 7200, 30000])
            deep = R.choice([deep + int(slept * 1e6 * R.choice([0.999, 0.6])), 500])
            change["sys/devices/system/cpu/cpuidle/low_power_idle_system_residency_us"] = f"{deep}\n"
        apply(change)
        files.update({k2: v for k2, v in change.items() if not isinstance(v, dict)})
        CLOCK["mono"] += dt
        CLOCK["boot"] += dt + slept
        CLOCK["wall"] += dt + slept
        d.woke()
        ticked = power or CLOCK["mono"] >= d.due
        if ticked:
            d.tick()
        if ticked or notified:
            profile = system.read(system.PROFILE)
            if profile != last and profile in system.MODES:
                last = profile
                d.on_profile_change(profile)
        out.append({"case": "step", "scenario": k, "change": change, "dt": dt, "slept": slept, "power": power,
                    "notified": notified, "panel_open": PANEL[0], "clock": dict(CLOCK), "effects": list(EFFECTS),
                    "daemon": daemon_view(d), "last": last})


def main():
    out = []
    for k in range(50):
        scenario(k, out)
    (HERE / "power_daemon.jsonl").write_text("".join(json.dumps(c) + "\n" for c in out))
    shutil.rmtree(TMP)
    print(f"{len(out)} cases -> {HERE / 'power_daemon.jsonl'}")


if __name__ == "__main__":
    main()
