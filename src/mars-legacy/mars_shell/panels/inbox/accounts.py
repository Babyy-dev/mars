"""The services an inbox can have, and switching one on and off. No GTK.

A service is a systemd user unit, mars-inbox@<id>.service (mars/.config/systemd/user):
enabled only once you add the account, so one nobody uses never runs. Removing it asks the
daemon to sign out first (the phone forgets this device), then disables the unit."""

import shutil
import subprocess
from pathlib import Path

from gi.repository import Gio, GLib

# (unit id, the name its daemon takes on the bus, how linking goes, step by step)
KNOWN = (
    ("whatsapp", "WhatsApp", ("Open WhatsApp on your phone", "Go to Settings, then Linked devices",
                              "Tap Link a device", "Point your phone at this code")),
    ("telegram", "Telegram", ("Open Telegram on your phone", "Go to Settings, then Devices",
                              "Tap Link Desktop Device", "Point your phone at this code")),
)
BINARY = Path.home() / ".local/bin/mars-inbox"


def unit(service_id: str) -> str:
    return f"mars-inbox@{service_id}.service"


def installed() -> bool:
    """The daemon is built (setup.sh builds it; the first build takes minutes)."""
    return BINARY.exists()


def systemctl(*args: str, then=None) -> None:
    """Run `systemctl --user ARGS` off the main loop; then(ok: bool)."""
    if not shutil.which("systemctl"):
        if then:
            then(False)
        return
    try:
        proc = Gio.Subprocess.new(["systemctl", "--user", *args],
                                  Gio.SubprocessFlags.STDOUT_SILENCE | Gio.SubprocessFlags.STDERR_SILENCE)
    except GLib.Error:
        if then:
            then(False)
        return

    def done(proc, result):
        try:
            proc.wait_finish(result)
            ok = proc.get_successful()
        except GLib.Error:
            ok = False
        if then:
            then(ok)
    proc.wait_async(None, done)


def add(service_id: str, then=None) -> None:
    """Start its daemon now and at every login. Not linked yet, it shows its code."""
    systemctl("reset-failed", unit(service_id), then=lambda _ok: systemctl(
        "enable", "--now", unit(service_id), then=then))


def remove(service_id: str, then=None) -> None:
    systemctl("disable", "--now", unit(service_id), then=then)


def enabled(service_id: str) -> bool:
    try:
        return subprocess.run(["systemctl", "--user", "-q", "is-enabled", unit(service_id)],
                              timeout=2).returncode == 0
    except (OSError, subprocess.SubprocessError):
        return False
