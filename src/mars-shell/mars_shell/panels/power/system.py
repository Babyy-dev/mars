"""What the machine says and does: sysfs (samsung_galaxybook, intel_pstate, RAPL,
UCSI), the saved state and history, and the actions the panel, CLI and daemon share.
"""

import fcntl
import json
import math
import os
import select
import socket
import sys
import threading
import time
from datetime import date, timedelta
from pathlib import Path


PROFILE = Path("/sys/firmware/acpi/platform_profile")
PROFILE_CHOICES = Path("/sys/firmware/acpi/platform_profile_choices")
POWER_SUPPLY = Path("/sys/class/power_supply")
FIRMWARE = Path("/sys/class/firmware-attributes/samsung-galaxybook/attributes")
CPUS = Path("/sys/devices/system/cpu")
# µs the whole platform has spent in its lowest-power state (S0ix) since power-on, counted by
# the firmware: in s2idle it should grow as fast as the clock, anything less is a device or
# wakeup holding it out. Plain sysfs, no embedded-controller trip. Starts over from 0 when
# the machine powers off, so after a hibernate it's smaller than before.
DEEP_SLEEP = CPUS / "cpuidle/low_power_idle_system_residency_us"
TYPEC = Path("/sys/class/typec")
RAPL = Path("/sys/class/powercap/intel-rapl:0")
HWMON = Path("/sys/class/hwmon")
KBD_LED = "samsung-galaxybook::kbd_backlight"

STATE_DIR = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state")) / "mars"
STATE = STATE_DIR / "power.json"
HISTORY = STATE_DIR / "power-history.jsonl"   # {"t", "c" capacity, "ac", "chg"} every SAMPLE_EVERY
HEALTH_LOG = STATE_DIR / "power-health.jsonl"  # {"d", "full", "design", "cycles"} once a day

# profile -> (label, glyph, OSD icon, intel_pstate energy_performance_preference)
MODES = {
    "low-power":   ("Low power",   "\U000F032A", "power-profile-power-saver-symbolic",  "power"),
    "quiet":       ("Quiet",       "\U000F0594", "weather-clear-night-symbolic",        "balance_power"),
    "balanced":    ("Balanced",    "\U000F05D1", "power-profile-balanced-symbolic",     "balance_performance"),
    "performance": ("Performance", "\U000F04C5", "power-profile-performance-symbolic",  "performance"),
}
TOGGLES = {  # firmware attribute -> (title, subtitle, glyph)
    "usb_charging":      ("USB charging when off", "Charge devices from USB while the laptop is off", "\U000F0553"),
    "power_on_lid_open": ("Power on with lid",     "Boot as soon as the lid is opened",                "\U000F0322"),
}
LIMIT_MIN, LIMIT_STEP = 50, 5
AC_PROFILE = "performance"  # forced while plugged in; the saved profile is the battery one
SAVER_AT, CRITICAL_AT = 20, 10
SAVER_SCREEN = 40           # battery saver caps screen brightness at this %
SAMPLE_EVERY = 120          # s between history samples
HISTORY_HOURS = 24          # what the graph shows (the file keeps twice that)
SLEEP_REPORT_MIN = 15 * 60  # s; shorter sleeps aren't worth a notification
DEEP_ENOUGH = 0.9           # share of a sleep in S0ix below which it's flagged (healthy: ~99.9%)
SLEEP_DRAIN_HIGH = 1.5      # %/h; a sleep that surely lost more than this is called a drain
# The fuel gauge reports charge in whole steps of 1% of full (33 mAh here), so a measured
# loss of n% means anything from n-1 to n+1. A rate is shown only once that error is small.
GAUGE_STEP = 1.0            # %
RATE_MIN_LOST = 3 * GAUGE_STEP


def sleep_rate(lost: float, hours: float) -> float | None:
    """%/h lost asleep, or None when the loss is too few gauge steps to say."""
    return lost / hours if hours > 0 and lost >= RATE_MIN_LOST else None


def sleep_drained(lost: float, hours: float) -> bool:
    """True only if even the lowest rate the gauge allows is a drain."""
    return hours > 0 and (lost - GAUGE_STEP) / hours > SLEEP_DRAIN_HIGH

# battery glyphs (bar and panel), by tenths of charge
GLYPHS = "󰁺󰁻󰁼󰁽󰁾󰁿󰂀󰂁󰂂󰁹"
GLYPHS_CHARGING = "󰢜󰂆󰂇󰂈󰢝󰂉󰢞󰂊󰂋󰂅"
GLYPH_PLUGGED = "\U000F06A5"  # plugged in, not charging (held at / draining to the limit)


def log(msg: str) -> None:
    print(msg, file=sys.stderr, flush=True)


# ── sysfs ─────────────────────────────────────────────────────────────────────

def read(path: Path, default: str = "") -> str:
    try:
        return path.read_text().strip()
    except OSError:
        return default


def num(path: Path, default: int = 0) -> int:
    try:
        return int(read(path))
    except ValueError:
        return default


def deep_sleep_s() -> float | None:
    us = num(DEEP_SLEEP, -1)
    return us / 1e6 if us >= 0 else None


def write(path: Path, value) -> None:
    with open(path, "w") as f:
        f.write(str(value))


def battery() -> Path | None:
    return next((p for p in sorted(POWER_SUPPLY.glob("BAT*")) if (p / "capacity").exists()), None)


def limit_path() -> Path | None:
    bat = battery()
    return bat / "charge_control_end_threshold" if bat and (bat / "charge_control_end_threshold").exists() else None


def on_ac() -> bool:
    return any(read(p / "type") == "Mains" and read(p / "online") == "1"
               for p in POWER_SUPPLY.iterdir())


def profile_choices() -> list[str]:
    return [p for p in read(PROFILE_CHOICES).split() if p in MODES]


def fmt_hours(hours: float) -> str:
    minutes = round(hours * 60)
    return f"{minutes // 60}h {minutes % 60:02d}m" if minutes >= 60 else f"{minutes}m"


def fmt_eta(hours: float) -> str:
    """An estimate, so no false precision: 5 min steps under an hour, 10 min above."""
    step = 5 if hours < 1 else 10
    return fmt_hours(max(step, step * round(hours * 60 / step)) / 60)


# what battery_info() needs, read one by one when the uevent file fails
BATTERY_ATTRS = ("status", "capacity", "charge_now", "charge_full", "charge_full_design",
                 "current_now", "voltage_now", "cycle_count")


def uevent(bat: Path) -> dict[str, str]:
    """All of a battery's attributes in one read. Each attribute file is its own trip to the
    embedded controller (8-16 ms, ~110 ms if it has to wake), so 9 of them cost 9 trips.

    The kernel gives up on the whole file when one attribute fails, and the Galaxy Book's
    charge_control_end_threshold does that once the firmware stops answering (after a
    hibernate, until /etc/mars/galaxybook has re-probed the driver). Then it's the trips,
    without that attribute: battery_info() falls back to the saved limit."""
    out = {}
    for line in read(bat / "uevent").splitlines():
        key, _, value = line.partition("=")
        out[key.removeprefix("POWER_SUPPLY_").lower()] = value
    if "capacity" not in out:
        out = {a: read(bat / a) for a in BATTERY_ATTRS if (bat / a).exists()}
    return out


# ── time left ─────────────────────────────────────────────────────────────────

ETA_TAU = 300  # s: how quickly the averaged current follows a change in use (63% after this long)
# The shown time counts down with the clock, and jumps to the fresh estimate only once it
# drifts this far from it: sooner when it's shorter, more reluctantly when it's longer.
ETA_DOWN, ETA_UP = 0.05, 0.10


def typical_drain(full: int) -> float | None:
    """µA: how fast the battery usually drains, from the last two days of history (pairs of
    samples both on battery and no further apart than the sampling allows, so sleep and the
    time plugged in don't count). None with under half an hour of it to go on."""
    hist = load_history(2 * HISTORY_HOURS)
    lost = secs = 0
    for a, b in zip(hist, hist[1:]):
        dt = b.get("t", 0) - a.get("t", 0)
        if not a.get("ac") and not b.get("ac") and 0 < dt <= 2.5 * SAMPLE_EVERY:
            lost, secs = lost + a.get("c", 0) - b.get("c", 0), secs + dt
    if secs < 1800 or lost <= 0 or not full:
        return None
    return lost / 100 * full / (secs / 3600)


class Eta:
    """Time left (or to the limit), from an averaged current instead of one reading.
    current_now follows whatever the CPU is doing that second: one idle minute here read
    anywhere from 0.66 to 1.18 A, i.e. 2h 08m to 3h 48m left.

    The average is time-weighted (readings come every 30 s, plus extras on plug and wake), and
    starts over whenever the battery switches between draining and charging. Unplugged, it
    starts from the usual drain rather than the first reading, and drifts to this session's
    within a few ETA_TAU. Monotonic time stops in suspend, so a sleep isn't averaged in.
    One instance serves the bar and the panel (both in the shell process), so they agree."""

    def __init__(self):
        self.lock = threading.Lock()
        self.mode = None

    def __call__(self, mode: str | None, current: int, remaining: float, full: int) -> tuple[float, float] | None:
        """(hours, averaged µA) for `remaining` µAh at the averaged current, or None.
        mode: "discharging", "charging", "draining" (on AC, down to the limit), or None."""
        t = time.monotonic()
        with self.lock:
            if mode != self.mode:
                self.mode, self.avg, self.at, self.shown = mode, None, t, None
                if mode == "discharging":
                    self.avg = typical_drain(full)
            if mode is None:
                return None
            if current > 0:
                if self.avg is None:
                    self.avg = float(current)
                else:
                    self.avg += (current - self.avg) * (1 - math.exp(-(t - self.at) / ETA_TAU))
                self.at = t
            if not self.avg or remaining <= 0:
                return None
            fresh = remaining / self.avg
            if self.shown:
                left = self.shown[0] - (t - self.shown[1]) / 3600
                if left > 0 and -ETA_DOWN < (fresh - left) / left < ETA_UP:
                    return left, self.avg
            self.shown = (fresh, t)
            return fresh, self.avg


eta = Eta()


def battery_info() -> dict | None:
    bat = battery()
    if not bat:
        return None
    u = uevent(bat)

    def n(key: str) -> int:
        try:
            return int(u.get(key, ""))
        except ValueError:
            return 0

    capacity, status = n("capacity"), u.get("status", "Unknown")
    if status in ("Charging", "Not charging", "Full") and not on_ac():
        status = "Discharging"  # just unplugged: the firmware's status lags the adapter by seconds
    now, full, design = n("charge_now"), n("charge_full"), n("charge_full_design")
    current, voltage = abs(n("current_now")), n("voltage_now")
    limit = (n("charge_control_end_threshold") or 100) if "charge_control_end_threshold" in u else saved_limit()
    watts = current * voltage / 1e12

    # Above the limit on AC, the firmware runs the laptop off the battery until
    # it is back down to the limit, but still reports "Charging".
    draining = status == "Charging" and capacity > limit
    charging = status == "Charging" and not draining

    target = full * limit / 100
    mode = "draining" if draining else "charging" if charging else "discharging" if status == "Discharging" else None
    left = eta(mode, current, {"draining": now - target, "charging": target - now}.get(mode, now), full)
    avg_watts = left[1] * voltage / 1e12 if left else watts

    detail = status
    if draining:
        detail = f"Plugged in · draining to {limit}%" + (f" · {fmt_eta(left[0])}" if left else "")
    elif status == "Discharging" and left:
        detail = f"{avg_watts:.1f} W · {fmt_eta(left[0])} left"
    elif charging and current:
        detail = f"Charging · {avg_watts:.0f} W" + (f" · {fmt_eta(left[0])} to {limit}%" if left else "")
    elif status == "Not charging":
        detail = f"Plugged in · held at {limit}%" if capacity >= limit - 2 else "Plugged in · not charging"
    elif status == "Full":
        detail = "Plugged in · full"

    return {
        "capacity": capacity, "status": status, "detail": detail, "limit": limit,
        "charging": charging, "draining": draining, "watts": watts,
        "now": now, "full": full, "design": design, "cycles": n("cycle_count"),
        "health": round(100 * full / design) if full and design else None,
    }


def charger() -> dict | None:
    """The USB-C port we're charging from. UCSI here reports the PD contract
    and current but not the voltage, so there's no honest wattage to show."""
    for port in sorted(TYPEC.glob("port[0-9]")):
        if "[sink]" not in read(port / "power_role") or not (TYPEC / f"{port.name}-partner").exists():
            continue
        mode = read(port / "power_operation_mode")
        supply = next(POWER_SUPPLY.glob(f"ucsi-source-psy-*:{int(port.name[4:]) + 1:03d}"), None)
        amps = num(supply / "current_now") / 1e6 if supply else 0
        pd = mode == "usb_power_delivery"
        kind = {"usb_power_delivery": "USB-C PD", "3.0A": "USB-C, 15 W", "1.5A": "USB-C, 7.5 W"}.get(mode, "USB-C, 5 V")
        return {"pd": pd, "label": f"{kind} · {amps:g} A" if pd and amps else kind}
    return {"pd": True, "label": "Adapter"} if on_ac() else None


def cpu_temp() -> float | None:
    for hwmon in HWMON.iterdir():
        if read(hwmon / "name") == "coretemp":
            return num(hwmon / "temp1_input") / 1000 or None
    return None


# ── state ─────────────────────────────────────────────────────────────────────

def load_state() -> dict:
    try:
        return json.loads(STATE.read_text())
    except (OSError, ValueError):
        return {}


def save_state(**changes) -> None:
    """Merge changes into the state file; a None value removes the key. The panel and the
    daemon both save (a mode picked in the panel wakes the daemon, which saves it too, at
    once), so each save holds a lock and writes its own temporary file."""
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    with open(STATE.with_suffix(".lock"), "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        state = {k: v for k, v in (load_state() | changes).items() if v is not None}
        tmp = STATE.with_name(f".{STATE.name}.{os.getpid()}")
        tmp.write_text(json.dumps(state, indent=2) + "\n")
        tmp.replace(STATE)


def load_jsonl(path: Path) -> list[dict]:
    try:
        lines = path.read_text().splitlines()
    except OSError:
        return []
    out = []
    for line in lines:
        try:
            out.append(json.loads(line))
        except ValueError:
            pass
    return out


def append_jsonl(path: Path, entry: dict) -> None:
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    with open(path, "a") as f:
        f.write(json.dumps(entry) + "\n")


def load_history(hours: float = HISTORY_HOURS) -> list[dict]:
    cutoff = time.time() - hours * 3600
    return [s for s in load_jsonl(HISTORY) if s.get("t", 0) >= cutoff]


def trim_history() -> None:
    keep = load_history(2 * HISTORY_HOURS)
    STATE_DIR.mkdir(parents=True, exist_ok=True)  # first run on a fresh machine
    tmp = HISTORY.with_suffix(".tmp")
    tmp.write_text("".join(json.dumps(s) + "\n" for s in keep))
    tmp.replace(HISTORY)


def health_trend() -> str | None:
    """'-1.2% since Oct 9': health change against an entry about a month old."""
    log = [e for e in load_jsonl(HEALTH_LOG) if e.get("full") and e.get("design")]
    if len(log) < 2:
        return None
    month_ago = (date.today() - timedelta(days=30)).isoformat()
    old = max((e for e in log if e["d"] <= month_ago), key=lambda e: e["d"], default=log[0])
    if date.fromisoformat(old["d"]) > date.today() - timedelta(days=7):
        return None  # too little history to mean anything
    new = log[-1]
    delta = 100 * (new["full"] / new["design"] - old["full"] / old["design"])
    return f"{delta:+.1f}% since {date.fromisoformat(old['d']):%b %-d}".replace("-", "−", 1)


# ── actions (panel + CLI) ─────────────────────────────────────────────────────

def set_epp(epp: str) -> None:
    for path in CPUS.glob("cpu[0-9]*/cpufreq/energy_performance_preference"):
        try:
            if read(path) != epp:
                write(path, epp)
        except OSError:
            pass  # no udev rule yet, or EPP locked by the governor


def sync_epp(profile: str) -> None:
    epp = MODES.get(profile, (None,) * 4)[3]
    if epp:
        set_epp(epp)


def remember_profile(profile: str) -> None:
    # On AC the mode is forced to AC_PROFILE and a manual pick only lasts until
    # the next plug/unplug, so only choices made on battery are remembered.
    if not on_ac():
        save_state(profile=profile)


def set_profile(profile: str) -> None:
    write(PROFILE, profile)
    sync_epp(profile)
    remember_profile(profile)


def saved_limit() -> int:
    state = load_state()
    path = limit_path()
    return state.get("charge_limit") or (num(path) if path else 100) or 100


def set_limit(limit: int) -> None:
    path = limit_path()
    if not path:
        raise OSError("no charge_control_end_threshold on this battery")
    write(path, limit)
    save_state(charge_limit=limit, full_once=None)


def set_full_once(on: bool) -> None:
    """Charge to 100% this time; the daemon puts the limit back on unplug."""
    path = limit_path()
    if not path:
        raise OSError("no charge_control_end_threshold on this battery")
    limit = saved_limit()
    write(path, 100 if on else limit)
    save_state(charge_limit=limit, full_once=True if on else None)


def set_toggle(name: str, on: bool) -> None:
    write(FIRMWARE / name / "current_value", int(on))


def input_nodes() -> list[str]:
    """What the user acts through: keyboards, mice, touchpads, touchscreens, tablets (udev's
    labels), not the lid switch, the power button or the audio jacks."""
    kinds = ("KEYBOARD", "MOUSE", "TOUCHPAD", "TOUCHSCREEN", "TABLET")
    nodes = []
    for dev in sorted(Path("/sys/class/input").glob("event*")):
        labels = read(Path("/run/udev/data") / f"c{read(dev / 'dev')}")
        if any(f"E:ID_INPUT_{kind}=1" in labels for kind in kinds):
            nodes.append(f"/dev/input/{dev.name}")
    return nodes


def open_inputs() -> dict[int, str]:
    """{fd: node} of those devices, opened to be read alongside the compositor (nothing is
    grabbed). Needs the `input` group, as the bar's swipes do; without it, {}."""
    fds = {}
    for node in input_nodes():
        try:
            fds[os.open(node, os.O_RDONLY | os.O_NONBLOCK | os.O_CLOEXEC)] = node
        except OSError:
            pass
    return fds


def drain_input(fd: int) -> bool | None:
    """Read off everything queued on an input device: whether there was anything, or None
    once the device is gone."""
    got = False
    while True:
        try:
            if not os.read(fd, 4096):
                return None
            got = True
        except BlockingIOError:
            return got
        except OSError:
            return None


def uevents() -> socket.socket:
    """power_supply changes (plug/unplug) arrive as kernel uevents, not sysfs notifications.
    Read them straight off netlink, in the caller's poll loop: no `udevadm monitor` child,
    which used to outlive us on every restart."""
    s = socket.socket(socket.AF_NETLINK, socket.SOCK_DGRAM, 15)  # NETLINK_KOBJECT_UEVENT
    s.bind((0, 1))  # group 1: the kernel's own broadcasts (any user may listen)
    return s


def power_event(s: socket.socket) -> bool:
    """Read one uevent; whether it was about a power supply."""
    return b"SUBSYSTEM=power_supply" in s.recv(65536)


def power_events(s: socket.socket) -> bool:
    """Read every uevent queued on the socket without blocking; whether any was about a
    power supply. The rest of what the kernel announces (USB, input, backlight, network...)
    is dropped here, so it costs no battery read."""
    hit = False
    while select.select([s], [], [], 0)[0]:
        try:
            hit = power_event(s) or hit
        except OSError:  # ENOBUFS: the kernel dropped some; one may have been ours
            return True
    return hit
