"""The hotspot, from the panel's side (no GTK): its settings, its state, its clients, and
turning it on and off. The work is root's: /etc/mars/hotspot, run as mars-hotspot@USER.service
(root/etc/mars/hotspot in the repo), which wheel may start and stop without a password
(root/etc/polkit-1/rules.d/50-mars-hotspot.rules)."""

import getpass
import json
import os
import re
import secrets
import subprocess
import tempfile
import time
from pathlib import Path

from gi.repository import Gio

SETTINGS = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "mars" / "hotspot.json"
STATE = Path("/run/mars-hotspot/state.json")
BOUND = Path(f"/var/lib/mars-hotspot/{getpass.getuser()}.json")  # root's: which device each pass went to
PASS_TTL = 24 * 3600  # s an unused guest pass works for (the root side's PASS_TTL)
LEASES = Path("/run/mars-hotspot/leases")
AP = "ap0"
UNIT = f"mars-hotspot@{getpass.getuser()}.service"
WORDS = "abcdefghjkmnpqrstuvwxyz23456789"  # no 0/o, 1/l/i: typed off a phone screen
MAC = re.compile(r"[0-9a-f]{2}(:[0-9a-f]{2}){5}")


def new_password() -> str:
    return "-".join("".join(secrets.choice(WORDS) for _ in range(4)) for _ in range(3))


def new_pass() -> dict:
    return {"id": secrets.token_hex(4), "password": new_password(), "made": time.time()}


def check(name: str, password: str) -> str:
    """Why the root side would refuse these (its settings()), or ""."""
    if not name or len(name.encode()) > 32 or any(ord(c) < 32 for c in name):
        return "Name: up to 32 characters"
    if not 8 <= len(password) <= 63:
        return "Password: 8 to 63 characters"
    if not re.fullmatch(r"[\x20-\x7e]+", password):
        return "Password: no accents or emoji"
    if password != password.strip():
        return "Password: no space at either end"
    return ""


def load() -> dict:
    """The settings, made (with this machine's name and a random password) the first time."""
    try:
        data = json.loads(SETTINGS.read_text())
        if isinstance(data, dict) and isinstance(data.get("name"), str) and isinstance(data.get("password"), str):
            for key, default in (("blocked", []), ("vpn", True), ("approve", True), ("allowed", []),
                                 ("passes", [])):
                data.setdefault(key, default)
            return data
    except (OSError, ValueError):
        pass
    data = {"name": os.uname().nodename, "password": new_password(), "blocked": [], "vpn": True,
            "approve": True, "allowed": [], "passes": []}
    save(data)
    return data


def save(data: dict) -> None:
    """Atomically, private (it holds the password); the root side notices and restarts the AP."""
    SETTINGS.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=SETTINGS.parent, prefix=".hotspot.", delete=False) as f:
        os.fchmod(f.fileno(), 0o600)
        json.dump(data, f, indent=1)
    os.replace(f.name, SETTINGS)


def edit(change) -> dict:
    """Read, change(settings) in place, write; the new settings. Always from the file: the
    panel and the bar's doorbell both change it, and neither may undo the other."""
    data = load()
    change(data)
    save(data)
    return data


def allow(mac: str) -> dict:
    def change(d):
        d["allowed"] = sorted(set(d["allowed"]) | {mac})
        d["blocked"] = [m for m in d["blocked"] if m != mac]
    return edit(change)


def block(mac: str) -> dict:
    """Off the hotspot, and kept off: its pass (if it joined with one) goes too."""
    taken = {i for i, b in bound().items() if b.get("mac") == mac}

    def change(d):
        d["blocked"] = sorted(set(d["blocked"]) | {mac})
        d["allowed"] = [m for m in d["allowed"] if m != mac]
        d["passes"] = [g for g in d["passes"] if g["id"] not in taken]
    return edit(change)


def bound() -> dict:
    """{pass id: {"mac", "at", "name"}}: the passes used, and by what."""
    try:
        data = json.loads(BOUND.read_text())
        return data if isinstance(data, dict) else {}
    except (OSError, ValueError):
        return {}


def live_passes(data: dict, used: dict) -> list[dict]:
    """The passes that still work: used ones, and unused ones not yet expired."""
    now = time.time()
    return [g for g in data["passes"] if g["id"] in used or now - g["made"] < PASS_TTL]


def state() -> dict:
    """The root side's state.json: {"state": starting|on|waiting|error, "detail", "freq", "channel",
    "width", "mode", "security", "since", "pending": [{"mac", "name"}] (approve: connected,
    waiting to be let through)}, or {"state": "off"} when it isn't running."""
    try:
        data = json.loads(STATE.read_text())
        return data if isinstance(data, dict) else {"state": "off"}
    except (OSError, ValueError):
        return {"state": "off"}


def clients() -> list[dict]:
    """Who's connected: [{mac, ip, name, seconds, down, up, dbm}], newest first. down/up are
    the device's (the laptop's tx is its download). Runs iw: call it off the main thread."""
    try:
        out = subprocess.run(["iw", "dev", AP, "station", "dump"], capture_output=True, text=True,
                             timeout=3).stdout
    except (OSError, subprocess.TimeoutExpired):
        return []
    leases = {}
    try:
        for line in LEASES.read_text().splitlines():
            parts = line.split()
            if len(parts) >= 4:
                leases[parts[1].lower()] = (parts[2], "" if parts[3] == "*" else parts[3])
    except OSError:
        pass
    found, cur = [], None
    for line in out.splitlines():
        if line.startswith("Station "):
            mac = line.split()[1].lower()
            ip, name = leases.get(mac, ("", ""))
            cur = {"mac": mac, "ip": ip, "name": name, "seconds": 0, "down": 0, "up": 0, "dbm": None}
            found.append(cur)
            continue
        if cur is None or ":" not in line:
            continue
        key, _, value = line.strip().partition(":")
        value = value.strip()
        try:
            if key == "connected time":
                cur["seconds"] = int(value.split()[0])
            elif key == "tx bytes":
                cur["down"] = int(value)
            elif key == "rx bytes":
                cur["up"] = int(value)
            elif key == "signal":
                cur["dbm"] = int(value.split()[0])
        except (ValueError, IndexError):
            pass
    return sorted(found, key=lambda c: c["seconds"])


def join_uri(name: str, password: str) -> str:
    """What the join-this-network QR code says (phones' cameras read it; qr.py draws it)."""
    esc = lambda s: re.sub(r'([\\;,:"])', r"\\\1", s)  # noqa: E731
    return f"WIFI:T:WPA;S:{esc(name)};P:{esc(password)};;"


def mib(n: int) -> str:
    """At most three figures: a row's subtitle has room for little."""
    for unit, size in (("GB", 1 << 30), ("MB", 1 << 20)):
        if n >= size:
            x = n / size
            return f"{x:.1f} {unit}" if x < 100 else f"{x:.0f} {unit}"
    return f"{n / 1024:.0f} KB"


def generation(mode: str | None) -> str:
    return {"ax": "Wi-Fi 6", "ac": "Wi-Fi 5", "n": "Wi-Fi 4"}.get(mode or "", "")


def systemctl(verb: str, done) -> None:
    """Start or stop the unit, asynchronously; done(error message or "")."""
    proc = Gio.Subprocess.new(["systemctl", verb, "--no-block", UNIT],
                              Gio.SubprocessFlags.STDOUT_SILENCE | Gio.SubprocessFlags.STDERR_PIPE)

    def finished(p, result):
        try:
            _, _, err = p.communicate_utf8_finish(result)
        except Exception as e:  # noqa: BLE001  (GLib.Error)
            done(str(e))
            return
        if p.get_exit_status() == 0:
            done("")
        elif "not found" in (err or "") or "not loaded" in (err or ""):
            done("The hotspot isn't installed yet: run setup (Super+Shift+R).")
        else:
            done((err or "").strip().splitlines()[-1] if err and err.strip() else f"systemctl {verb} failed")

    proc.communicate_utf8_async(None, None, finished)
