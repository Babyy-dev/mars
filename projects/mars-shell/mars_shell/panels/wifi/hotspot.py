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
from pathlib import Path

from gi.repository import Gio

SETTINGS = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "mars" / "hotspot.json"
STATE = Path("/run/mars-hotspot/state.json")
LEASES = Path("/run/mars-hotspot/leases")
AP = "ap0"
UNIT = f"mars-hotspot@{getpass.getuser()}.service"
WORDS = "abcdefghjkmnpqrstuvwxyz23456789"  # no 0/o, 1/l/i: typed off a phone screen
MAC = re.compile(r"[0-9a-f]{2}(:[0-9a-f]{2}){5}")


def new_password() -> str:
    return "-".join("".join(secrets.choice(WORDS) for _ in range(4)) for _ in range(3))


def check(name: str, password: str) -> str:
    """Why the root side would refuse these (its settings()), or ""."""
    if not name or len(name.encode()) > 32:
        return "The name needs 1 to 32 bytes."
    if any(ord(c) < 32 for c in name):
        return "The name can't have control characters."
    if not 8 <= len(password) <= 63:
        return "The password needs 8 to 63 characters."
    if not re.fullmatch(r"[\x20-\x7e]+", password):
        return "The password can only use plain keyboard characters (no accents or emoji)."
    if password != password.strip():
        return "The password can't start or end with a space."
    return ""


def load() -> dict:
    """The settings, made (with this machine's name and a random password) the first time."""
    try:
        data = json.loads(SETTINGS.read_text())
        if isinstance(data, dict) and isinstance(data.get("name"), str) and isinstance(data.get("password"), str):
            data.setdefault("blocked", [])
            return data
    except (OSError, ValueError):
        pass
    data = {"name": os.uname().nodename, "password": new_password(), "blocked": []}
    save(data)
    return data


def save(data: dict) -> None:
    """Atomically, private (it holds the password); the root side notices and restarts the AP."""
    SETTINGS.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", dir=SETTINGS.parent, prefix=".hotspot.", delete=False) as f:
        os.fchmod(f.fileno(), 0o600)
        json.dump(data, f, indent=1)
    os.replace(f.name, SETTINGS)


def state() -> dict:
    """The root side's state.json: {"state": starting|on|waiting|error, "detail", "freq", "channel",
    "width", "mode", "security", "since"}, or {"state": "off"} when it isn't running."""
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


def qr_png(name: str, password: str) -> bytes | None:
    """The join-this-network QR code phones' cameras read, as a PNG (qrencode)."""
    esc = lambda s: re.sub(r'([\\;,:"])', r"\\\1", s)  # noqa: E731
    try:
        return subprocess.run(["qrencode", "-t", "PNG", "-s", "8", "-m", "2", "-o", "-",
                               f"WIFI:T:WPA;S:{esc(name)};P:{esc(password)};;"],
                              capture_output=True, timeout=5, check=True).stdout
    except (OSError, subprocess.SubprocessError):
        return None


def mib(n: int) -> str:
    if n < 1 << 20:
        return f"{n / 1024:.0f} KB"
    if n < 1 << 30:
        return f"{n / (1 << 20):.1f} MB"
    return f"{n / (1 << 30):.2f} GB"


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
