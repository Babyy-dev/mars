#!/usr/bin/env python3
"""Goldens for the power module (read-only half), from today's Python (INTERFACE.md 7.1).

    python3 -I goldens/make_power.py      (from core/; writes goldens/power.jsonl)

Each case builds a fake sysfs root and state directory in a temp dir, points
panels/power/system.py's paths (and the copies panel.py and bar/sources.py imported) at
them, freezes time.time()/time.monotonic()/date.today(), and runs the real code:

  - fmt: fmt_hours, fmt_eta, sleep_rate, sleep_drained over a spread of values
  - step: one reading in a scenario (the Eta and the CPU baseline carry over between a
    scenario's steps): PowerPanel.gather + show_data with a stand-in `self` whose widgets
    record what they're set to, and the bar's Battery.read_now on the same battery_info
  - charger: system.charger() over USB-C port trees
  - trend: system.health_trend() over health logs
  - sleep: the panel's "Last sleep" row (refresh_details) over last_sleep records
  - tooltip: the bar's CPU tooltip text

TZ is Europe/Berlin. The Rust test (daemon/src/modules/power/goldens.rs) builds the same
trees from the case and compares.
"""

import json
import os
import random
import shutil
import sys
import tempfile
import time
import warnings
from datetime import date, datetime
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
SHELL = HERE.parents[2] / "mars-legacy"
TMP = Path(tempfile.mkdtemp())
os.environ.update({"TZ": "Europe/Berlin", "LC_ALL": "C", "XDG_STATE_HOME": str(TMP / "unused")})
time.tzset()
sys.path.insert(0, str(SHELL))
warnings.simplefilter("ignore")

from mars_shell.panels.power import system
from mars_shell.panels.power import panel as power_panel
from mars_shell.panels.bar import sources

ROOT = TMP / "root"
STATE = TMP / "state"


class Clock:
    wall = 0.0
    mono = 0.0

    @classmethod
    def time(cls):
        return cls.wall

    @classmethod
    def monotonic(cls):
        return cls.mono


class FakeTime(SimpleNamespace):
    pass


fake_time = FakeTime(time=Clock.time, monotonic=Clock.monotonic, sleep=lambda s: None)


class FakeDate(date):
    @classmethod
    def today(cls):
        return date.fromtimestamp(Clock.wall)


system.time = fake_time
system.date = FakeDate
power_panel.time = fake_time
power_panel.date = FakeDate


def point_paths():
    for mod in (system, power_panel, sources):
        for name, rel in (("PROFILE", "sys/firmware/acpi/platform_profile"),
                          ("PROFILE_CHOICES", "sys/firmware/acpi/platform_profile_choices"),
                          ("POWER_SUPPLY", "sys/class/power_supply"),
                          ("FIRMWARE", "sys/class/firmware-attributes/samsung-galaxybook/attributes"),
                          ("CPUS", "sys/devices/system/cpu"),
                          ("DEEP_SLEEP", "sys/devices/system/cpu/cpuidle/low_power_idle_system_residency_us"),
                          ("TYPEC", "sys/class/typec"),
                          ("RAPL", "sys/class/powercap/intel-rapl:0"),
                          ("HWMON", "sys/class/hwmon")):
            if hasattr(mod, name):
                setattr(mod, name, ROOT / rel)
    system.STATE_DIR = STATE
    system.STATE = STATE / "power.json"
    system.HISTORY = STATE / "power-history.jsonl"
    system.HEALTH_LOG = STATE / "power-health.jsonl"


point_paths()


def build(files: dict, state: str | None, history: list[str], health: list[str]) -> None:
    for d in (ROOT, STATE):
        if d.exists():
            shutil.rmtree(d)
        d.mkdir(parents=True)
    (ROOT / "sys/class/power_supply").mkdir(parents=True)
    (ROOT / "sys/class/hwmon").mkdir(parents=True)
    (ROOT / "sys/class/typec").mkdir(parents=True)
    for rel, text in files.items():
        p = ROOT / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        if text is None:
            p.mkdir(exist_ok=True)
        else:
            p.write_text(text)
    if state is not None:
        (STATE / "power.json").write_text(state)
    if history:
        (STATE / "power-history.jsonl").write_text("".join(line + "\n" for line in history))
    if health:
        (STATE / "power-health.jsonl").write_text("".join(line + "\n" for line in health))


class W:
    """A widget that remembers what it was set to."""

    def __init__(self, reveal=False):
        self.label = None
        self.visible = None
        self.classes = set()
        self.reveal = reveal
        self.value = None
        self.state = None
        self.active = None

    def set_label(self, s):
        self.label = s

    def set_visible(self, v):
        self.visible = bool(v)

    def add_css_class(self, c):
        self.classes.add(c)

    def remove_css_class(self, c):
        self.classes.discard(c)

    def get_reveal_child(self):
        return self.reveal

    def set_value(self, v):
        self.value = v

    def set_state(self, v):
        self.state = v

    def set_active(self, v):
        self.active = v

    def queue_draw(self):
        pass


def stand_in():
    s = SimpleNamespace(built=True, syncing=False, reading=False, energy=None, history=[], history_at=0.0,
                        limit_timer=0, green=None)
    for name in ("batt_glyph", "batt_pct", "batt_detail", "batt_footer", "bar", "chart", "axis", "chart_empty",
                 "mode_note", "cpu_stats", "limit_value", "limit_hint", "once_button", "limit_scale", "error"):
        setattr(s, name, W())
    s.revealer = W()
    s.rows = {k: (W(), W()) for k in ("charger", "sleep", "capacity")}
    for name in ("show_limit", "cpu_line", "refresh_details", "show_data"):
        setattr(s, name, getattr(power_panel.PowerPanel, name).__get__(s))
    return s


def panel_view(s, has_modes, has_limit, switches):
    out = {"glyph": s.batt_glyph.label, "pct": s.batt_pct.label, "detail": s.batt_detail.label,
           "footer": s.batt_footer.label, "bar": sorted(s.bar.classes)}
    if has_modes:
        out["note"] = s.mode_note.label
        out["cpu"] = s.cpu_stats.label
        out["active"] = sorted(p for p, b in s.mode_buttons.items() if b.active)
    if has_limit:
        out["limit"] = [s.limit_value.label, s.limit_hint.label, s.once_button.visible, "active" in s.once_button.classes]
    out["switches"] = {n: w.state for n, w in switches.items()}
    if s.revealer.reveal:
        out["rows"] = {k: v.label if v.visible else None for k, (_, v) in s.rows.items()}
        out["graph"] = s.chart.visible
        out["hist_len"] = len(s.history)
    return out


R = random.Random(20261114)
MODES = list(system.MODES)


def uevent_text(f: dict) -> str:
    lines = ["DEVTYPE=power_supply", "POWER_SUPPLY_NAME=BAT1", "POWER_SUPPLY_TYPE=Battery"]
    for k, v in f.items():
        lines.append(f"POWER_SUPPLY_{k.upper()}={v}")
    return "\n".join(lines) + "\n"


def numtext(v):
    """Integers as sysfs writes them, now and then in a form Python's int() also takes."""
    r = R.random()
    if r < 0.04:
        return f" {v} "
    if r < 0.06 and abs(v) >= 1000:
        s = str(abs(v))
        return ("-" if v < 0 else "") + s[:-3] + "_" + s[-3:]
    if r < 0.07:
        return "garbage"
    return str(v)


def battery_files(b: dict, ac: bool, opts: dict) -> dict:
    files = {"sys/class/power_supply/ADP1/type": "Mains\n",
             "sys/class/power_supply/ADP1/online": ("1" if ac else "0") + "\n"}
    if opts.get("usb_supply"):
        files["sys/class/power_supply/ucsi-source-psy-USBC000:001/type"] = "USB\n"
        files["sys/class/power_supply/ucsi-source-psy-USBC000:001/online"] = "1\n"
        files["sys/class/power_supply/ucsi-source-psy-USBC000:001/current_now"] = f"{opts['usb_supply']}\n"
    if opts.get("no_battery"):
        files["sys/class/power_supply/BAT0/type"] = "Battery\n"
        return files
    bat = opts.get("bat", "BAT1")
    fields = {"status": b["status"], "present": "1", "cycle_count": numtext(b["cycles"]),
              "voltage_now": numtext(b["voltage"]), "current_now": numtext(b["current"]),
              "charge_full_design": numtext(b["design"]), "charge_full": numtext(b["full"]),
              "charge_now": numtext(b["now"])}
    if opts.get("threshold_in_uevent", True) and b.get("threshold") is not None:
        fields["charge_control_end_threshold"] = b["threshold"]
    fields["capacity"] = numtext(b["capacity"])
    if opts.get("uevent_broken"):
        files[f"sys/class/power_supply/{bat}/uevent"] = "DEVTYPE=power_supply\nPOWER_SUPPLY_NAME=BAT1\n"
    else:
        files[f"sys/class/power_supply/{bat}/uevent"] = uevent_text(fields)
    for k in system.BATTERY_ATTRS:
        key = {"capacity": "capacity", "status": "status"}.get(k, k)
        src = {"charge_now": "now", "charge_full": "full", "charge_full_design": "design", "current_now": "current",
               "voltage_now": "voltage", "cycle_count": "cycles"}.get(k, k)
        if opts.get("drop_attr") == k:
            continue
        files[f"sys/class/power_supply/{bat}/{key}"] = str(b[src]) + "\n"
    if b.get("threshold") is not None and opts.get("threshold_file", True):
        files[f"sys/class/power_supply/{bat}/charge_control_end_threshold"] = f"{b['threshold']}\n"
    if opts.get("second_bat"):
        files["sys/class/power_supply/BAT9/capacity"] = "5\n"
        files["sys/class/power_supply/BAT9/uevent"] = uevent_text({"status": "Unknown", "capacity": "5"})
    return files


def history_lines(wall: float, kind: str) -> list[str]:
    """Two stretches: one just outside the 48 h the usual drain looks at, one ending now."""
    out = []
    if kind == "none":
        return out
    c = 95
    for start, end in ((wall - 50 * 3600, wall - 47 * 3600), (wall - 3 * 3600, wall)):
        t = start
        while t < end:
            ac = 0 if kind != "ac" else 1
            gap = R.choice([120, 120, 120, 121, 300, 301, 4000]) if kind == "gappy" else 120
            out.append(json.dumps({"t": int(t), "c": c, "ac": ac, "chg": 0}))
            t += gap
            if R.random() < 0.3:
                c = max(1, c - 1)
    if kind == "junk":
        out.insert(3, "not json")
        out.insert(5, json.dumps({"t": int(wall) - 100}))
    return out


def health_lines(wall: float, kind: str) -> list[str]:
    today = date.fromtimestamp(wall)
    if kind == "none":
        return []
    days = {"month": [70, 40, 31, 30, 29, 10, 1], "young": [5, 3, 1], "week": [8, 2], "old": [400, 200, 0],
            "zero": [40, 1]}[kind]
    out = []
    full = 3_400_000
    for d in days:
        day = date.fromordinal(today.toordinal() - d).isoformat()
        e = {"d": day, "full": full if kind != "zero" or d != 40 else 0, "design": 4_023_000, "cycles": 500 - d}
        out.append(json.dumps(e))
        full -= R.choice([0, 1000, 7000, -3000])
    return out


def random_battery(prev=None):
    status = R.choice(["Charging", "Charging", "Charging", "Discharging", "Discharging", "Not charging", "Full", "Unknown"])
    design = R.choice([4_023_000, 4_023_000, 0])
    full = R.choice([3_300_000, 3_412_345, 0]) if design else R.choice([3_300_000, 0])
    capacity = R.choice([0, 3, 9, 10, 11, 19, 20, 21, 50, 77, 78, 79, 80, 81, 99, 100, 105, -5])
    now = int(full * max(0, capacity) / 100) if full else R.choice([0, 1_000_000])
    current = R.choice([0, 450_000, 900_000, 1_250_000, -1_100_000, 2_400_000])
    return {"status": status, "capacity": capacity, "full": full, "design": design, "now": now, "current": current,
            "voltage": R.choice([16_064_000, 15_200_000, 15_200_000, 0]), "cycles": R.choice([562, 0]),
            "threshold": R.choice([80, 80, 100, 0, 85, None, "x"])}


def state_text(kind: dict) -> str | None:
    if kind.get("broken"):
        return "{not json"
    if kind.get("missing"):
        return None
    s = {}
    for k in ("charge_limit", "full_once", "saver", "details_open", "profile", "last_sleep"):
        if k in kind:
            s[k] = kind[k]
    return json.dumps(s)


def run_step(scn, step):
    files = dict(scn["base_files"])
    files.update(step["files"])
    Clock.wall, Clock.mono = step["wall"], step["mono"]
    build(files, scn["state"], scn["history"], scn["health"])
    s = scn["self"]
    has_modes = bool(system.profile_choices())
    has_limit = bool(system.limit_path())
    if has_modes:
        s.mode_buttons = {p: W() for p in system.profile_choices()}
    elif hasattr(s, "mode_buttons"):
        del s.mode_buttons
    switches = {n: W() for n in system.TOGGLES if (system.FIRMWARE / n / "current_value").exists()}
    s.switches = switches
    s.revealer.reveal = bool(json.loads(scn["state"]).get("details_open")) if scn["state"] and not scn["state"].startswith("{not") else False
    got = {}
    power_panel.GLib = SimpleNamespace(idle_add=lambda fn, d: got.update(d=d), SOURCE_REMOVE=False)
    power_panel.PowerPanel.gather(s, s.revealer.reveal, s.history_at)
    d = got["d"]
    s.show_data(d)
    info = d["info"]
    sources.battery_info = lambda: info
    bar = sources.Battery.read_now()
    sources.battery_info = system.battery_info
    return {"info": info, "bar": list(bar) if bar else None,
            "panel": panel_view(s, has_modes, has_limit, switches)}


def scenarios(n: int):
    for k in range(n):
        wall = 1_794_600_000.0 + R.randrange(0, 90 * 86400)
        mono = 5000.0 + R.randrange(4000) * 0.25
        opts = {}
        r = R.random()
        if r < 0.06:
            opts["no_battery"] = True
        elif r < 0.12:
            opts["uevent_broken"] = True
            if R.random() < 0.5:
                opts["drop_attr"] = R.choice(system.BATTERY_ATTRS)
        elif r < 0.16:
            opts["second_bat"] = True
        if R.random() < 0.2:
            opts["threshold_in_uevent"] = False
        if R.random() < 0.1:
            opts["threshold_file"] = False
        if R.random() < 0.2:
            opts["usb_supply"] = R.choice([0, 1500000])
        base = {"sys/firmware/acpi/platform_profile": R.choice(MODES + ["low-power", "custom", ""]) + "\n"}
        if R.random() < 0.9:
            base["sys/firmware/acpi/platform_profile_choices"] = R.choice(
                ["low-power quiet balanced performance\n", "low-power balanced performance cool\n", "custom\n", ""])
        for name in system.TOGGLES:
            if R.random() < 0.8:
                base[f"sys/class/firmware-attributes/samsung-galaxybook/attributes/{name}/current_value"] = R.choice(["1\n", "0\n", " 1 \n"])
        if R.random() < 0.8:
            base["sys/class/hwmon/hwmon2/name"] = "acpitz\n"
            base["sys/class/hwmon/hwmon2/temp1_input"] = "61000\n"
            base["sys/class/hwmon/hwmon7/name"] = "coretemp\n"
            base["sys/class/hwmon/hwmon7/temp1_input"] = R.choice(["51000\n", "0\n", "48500\n"])
        rapl = R.random() < 0.7
        if rapl:
            base["sys/class/powercap/intel-rapl:0/max_energy_range_uj"] = "262143328850\n"
        state = {}
        if R.random() < 0.08:
            state = {"broken": True}
        elif R.random() < 0.08:
            state = {"missing": True}
        else:
            if R.random() < 0.7:
                state["charge_limit"] = R.choice([80, 80, 85, 0, 90.0, 100])
            if R.random() < 0.2:
                state["full_once"] = R.choice([True, False])
            if R.random() < 0.35:
                state["saver"] = True
            state["details_open"] = R.random() < 0.6
            if R.random() < 0.7:
                state["last_sleep"] = R.choice([
                    {"t": int(wall) - 3600, "hours": 0.73, "lost": 0.0, "deep": 0.999},
                    {"t": int(wall) - 30 * 3600, "hours": 7.6, "lost": 4.5, "deep": 0.62},
                    {"t": int(wall) - 4 * 86400, "hours": 2.0, "lost": 3.0, "hibernated": True},
                    {"t": int(wall) - 600, "hours": 0, "lost": 1.0},
                ])
        hist = R.choice(["none", "drain", "drain", "ac", "gappy", "junk"])
        scn = {"base_files": base, "opts": opts, "state": state_text(state), "history": history_lines(wall, hist),
               "health": health_lines(wall, R.choice(["none", "month", "young", "week", "old", "zero"])),
               "self": stand_in()}
        system.eta = system.Eta()
        battery = random_battery()
        ac = R.random() < 0.5
        energy = R.randrange(0, 262143328850)
        for i in range(R.randrange(3, 10)):
            if i and R.random() < 0.5:
                battery = dict(battery, **{k: v for k, v in random_battery().items() if R.random() < 0.4})
            if R.random() < 0.15:
                ac = not ac
            if i and R.random() < 0.3:
                battery["current"] = max(1, battery["current"] + R.choice([-20000, 10000, 30000]))
            dt = R.choice([0.25, 0.375, 0.75, 2, 2, 30, 30, 30, 61, 400, 3000])
            mono += dt
            wall += dt
            energy = (energy + int(dt * R.choice([4e6, 12e6]))) % 262143328850
            extra = {"sys/class/powercap/intel-rapl:0/energy_uj": f"{energy}\n"} if rapl else {}
            files = battery_files(battery, ac, opts)
            files.update(extra)
            out = run_step(scn, {"files": files, "wall": wall, "mono": mono})
            if i == 0:
                yield {"case": "scenario", "scenario": k, "base": scn["base_files"], "state": scn["state"],
                       "history": scn["history"], "health": scn["health"]}
            yield {"case": "step", "scenario": k, "files": files, "wall": wall, "mono": mono, **out}


def boundary_scenario(k: int):
    """Not charging around the limit: held at it from limit - 2 up. 30 s apart, with the
    details open and a history sample about to leave the graph's 24 h: the history is
    re-read only once more than 60 s have passed (at +90 s, not at +60 s)."""
    wall, mono = 1_794_700_000.0, 9000.0
    history = [json.dumps({"t": int(wall) + 30 - 86400 + 30, "c": 90, "ac": 1, "chg": 0}),
               json.dumps({"t": int(wall) - 600, "c": 80, "ac": 1, "chg": 0}),
               json.dumps({"t": int(wall) - 300, "c": 80, "ac": 1, "chg": 0})]
    scn = {"base_files": {"sys/firmware/acpi/platform_profile": "balanced\n"}, "opts": {},
           "state": json.dumps({"charge_limit": 80, "details_open": True}), "history": history, "health": [],
           "self": stand_in()}
    system.eta = system.Eta()
    for i, cap in enumerate((76, 77, 78, 79, 80, 81, 82)):
        b = {"status": "Not charging", "capacity": cap, "full": 3_300_000, "design": 4_023_000, "now": 33_000 * cap,
             "current": 0, "voltage": 16_000_000, "cycles": 5, "threshold": 80}
        files = battery_files(b, True, {})
        mono += 30
        wall += 30
        out = run_step(scn, {"files": files, "wall": wall, "mono": mono})
        if i == 0:
            yield {"case": "scenario", "scenario": k, "base": scn["base_files"], "state": scn["state"],
                   "history": history, "health": []}
        yield {"case": "step", "scenario": k, "files": files, "wall": wall, "mono": mono, **out}


def fmt_cases():
    values = [0, 0.001, 1 / 120, 1 / 60, 0.0249, 0.025, 0.04, 0.0416, 0.0417, 0.5, 0.95, 0.99, 0.9916, 1, 1.0001,
              1.04, 1.0833, 1.75, 2.125, 7.6, 7.66, 9.99, 10, 23.99, 100]
    values += [R.random() * 12 for _ in range(60)]
    for h in values:
        yield {"case": "fmt", "hours": h, "fmt_hours": system.fmt_hours(h), "fmt_eta": system.fmt_eta(h)}
    for lost, hours in [(0, 1), (2.9, 1), (3, 1), (3, 0), (4.5, 7.6), (2.5, 1), (2.6, 1.0), (10, 0.5), (-1, 2)]:
        yield {"case": "rate", "lost": lost, "hours": hours, "rate": system.sleep_rate(lost, hours),
               "drained": system.sleep_drained(lost, hours)}


def charger_cases():
    variants = [
        {},
        {"port0": ("source [sink]", "usb_power_delivery"), "port0-partner": True, "psy:001": "3000000"},
        {"port0": ("source [sink]", "usb_power_delivery"), "port0-partner": True, "psy:001": "0"},
        {"port0": ("source [sink]", "usb_power_delivery"), "port0-partner": True},
        {"port0": ("[source] sink", "usb_power_delivery"), "port0-partner": True, "port1": ("source [sink]", "1.5A"),
         "port1-partner": True, "psy:002": "1500000"},
        {"port1": ("source [sink]", "3.0A"), "port1-partner": True},
        {"port1": ("source [sink]", "default"), "port1-partner": True},
        {"port0": ("source [sink]", "1.5A")},
        {"port0": ("source [sink]", "usb_power_delivery"), "port0-partner": True, "psy:001": "1234567"},
        {"port10": ("source [sink]", "usb_power_delivery"), "port10-partner": True},
    ]
    for v in variants:
        for ac in (False, True):
            files = {"sys/class/power_supply/ADP1/type": "Mains\n",
                     "sys/class/power_supply/ADP1/online": ("1" if ac else "0") + "\n"}
            for k, val in v.items():
                if k.startswith("psy:"):
                    files[f"sys/class/power_supply/ucsi-source-psy-USBC000{k[3:]}/current_now"] = val + "\n"
                elif k.endswith("-partner"):
                    files[f"sys/class/typec/{k}/supports_usb_power_delivery"] = "yes\n"
                else:
                    files[f"sys/class/typec/{k}/power_role"] = val[0] + "\n"
                    files[f"sys/class/typec/{k}/power_operation_mode"] = val[1] + "\n"
            build(files, None, [], [])
            yield {"case": "charger", "files": files, "out": system.charger()}


def trend_cases():
    for kind in ("none", "month", "young", "week", "old", "zero"):
        for _ in range(3):
            wall = 1_794_600_000.0 + R.randrange(0, 400 * 86400)
            Clock.wall = wall
            health = health_lines(wall, kind)
            if R.random() < 0.3 and health:
                health.insert(1, "{broken")
            build({}, None, [], health)
            yield {"case": "trend", "wall": wall, "health": health, "out": system.health_trend()}


def sleep_cases():
    s = stand_in()
    base = 1_794_600_000.0
    records = [None, {}, {"t": base - 10, "hours": 0}, {"t": base - 10, "hours": 0.25, "lost": 0},
               {"t": base - 10, "hours": 0.73, "lost": 0.0, "deep": 0.999},
               {"t": base - 10, "hours": 7.6, "lost": 4.5, "deep": 0.62},
               {"t": base - 10, "hours": 7.6, "lost": 2.0, "deep": 0.895},
               {"t": base - 10, "hours": 1.0, "lost": 12.0, "hibernated": True, "deep": 0.1},
               {"t": base - 10, "hours": 1.0, "lost": 1e7}, {"t": base - 10, "hours": 3.25, "lost": 3}]
    for rec in records:
        for back in (0, 3600 * 11, 86400, 86400 * 2, 86400 * 9):
            if rec and "t" in rec:
                rec = dict(rec, t=rec["t"] - back)
            for wall in (base, base + 8 * 3600):
                Clock.wall = wall
                state = {"last_sleep": rec} if rec is not None else {}
                info = {"capacity": 50, "status": "Discharging", "charging": False, "limit": 80,
                        "full": 3300000, "design": 4023000}
                s.revealer.reveal = True
                s.history = []
                power_panel.PowerPanel.refresh_details(s, info, state, False,
                                                       {"charger": None, "trend": None})
                row = s.rows["sleep"][1]
                yield {"case": "sleep", "wall": wall, "record": rec, "out": row.label if row.visible else None}


def tooltip_cases():
    from mars_shell.panels.bar import panel as bar_panel
    tip = SimpleNamespace(set_text=lambda t: tip.__dict__.update(text=t))
    for load in (0.0, 0.125, 1.005, 3.14159, 12.5):
        for temp in (None, 0.0, 51.0, 48.5, 49.5):
            bar_panel.os = SimpleNamespace(getloadavg=lambda: (load, 0.0, 0.0))
            bar_panel.cpu_temp = lambda: temp
            bar_panel.BarPanel.cpu_tooltip(None, None, 0, 0, False, tip)
            yield {"case": "tooltip", "load": load, "temp": temp, "out": tip.text}


def main():
    out = HERE / "power.jsonl"
    n = 0
    with open(out, "w", encoding="utf-8") as f:
        for gen in (fmt_cases(), charger_cases(), trend_cases(), sleep_cases(), tooltip_cases(), scenarios(70), boundary_scenario(70)):
            for case in gen:
                f.write(json.dumps(case, ensure_ascii=False) + "\n")
                n += 1
    shutil.rmtree(TMP)
    print(f"{n} cases -> {out}")


if __name__ == "__main__":
    main()
