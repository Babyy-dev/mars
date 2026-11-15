"""Claude at work keeps the laptop awake: the idle sleep waits until it's done. No GTK.

While any session works, $XDG_RUNTIME_DIR/mars-shell/claude-busy holds a line saying so,
which the lock screen shows (hyprlock.conf) and mars-idle-sleep reads: at the end of
hypridle's timeouts it sleeps only if the file isn't there, else it leaves sleep-due. Once
the last session is done and sleep is due (you're still away), this sleeps the laptop,
GRACE_S later. A battery running low, or a hold longer than HOLD_MAX_S, sleeps it anyway.
Coming back (any input) clears sleep-due: nothing happens.

Only sessions on this machine count: one on another (over Remote-SSH) works on while
this one sleeps.

The idle sleep waits on its own. The lid waits only when you ask, once: the lid toggle in
the Claude panel puts LID_ARMED here, and the next lid close while Claude works locks
the screen and turns it off, then leaves sleep-due like the idle sleep does
(mars-clamshell). Opening the lid turns the toggle off again. While the lid is shut, a hot
CPU (HOT_C, HOT_CHECKS in a row) sleeps it anyway: it may be in a bag. The power key and
Sleep in the session panel never wait."""

import os
import time
from pathlib import Path

from gi.repository import Gio, GLib

from mars_shell.shared.spawn import launch

from .sessions import BUSY, Sessions

DIR = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}") / "mars-shell"
BUSY_FILE = DIR / "claude-busy"
DUE = DIR / "sleep-due"
LID_ARMED = DIR / "lid-awake"  # read by mars-clamshell
LID = Path("/proc/acpi/button/lid")
GRACE_S = 60           # done, still away: sleep this long after
CHECK_S = 30           # while sleep waits: how often the battery (and, lid shut, the heat) is looked at
HOLD_MAX_S = 3 * 3600  # the longest sleep waits for Claude
LOW = 15               # % on battery: sleep anyway
HOT_C = 90             # °C, the CPU package, lid shut: sleep anyway once it stays there
HOT_CHECKS = 3         # ... for this many checks in a row (a build's spike passes)


class Awake:
    def __init__(self, sessions: Sessions):
        self.sessions = sessions
        self.line = None
        self.grace = 0
        self.check = 0
        self.hot = 0
        DIR.mkdir(parents=True, exist_ok=True)
        self.monitor = Gio.File.new_for_path(str(DUE)).monitor_file(Gio.FileMonitorFlags.NONE, None)
        self.monitor.connect("changed", lambda *_a: self.update())
        sessions.watch(self.update)
        self.update()

    def update(self) -> None:
        busy = self.sessions.count(BUSY, here=True)
        self.write(lock_line(busy))
        due = DUE.exists()
        if due and not busy:
            if not self.grace:
                self.grace = GLib.timeout_add_seconds(GRACE_S, self.done)
        elif self.grace:
            GLib.source_remove(self.grace)
            self.grace = 0
        if due and busy and not self.check:
            self.hot = 0
            self.check = GLib.timeout_add_seconds(CHECK_S, self.watchful)
        elif not (due and busy) and self.check:
            GLib.source_remove(self.check)
            self.check = 0

    def write(self, line: str) -> None:
        if line == self.line:
            return
        self.line = line
        try:
            if line:
                tmp = BUSY_FILE.with_suffix(".tmp")
                tmp.write_text(line + "\n")
                tmp.replace(BUSY_FILE)
            else:
                BUSY_FILE.unlink(missing_ok=True)
        except OSError:
            pass

    def done(self) -> bool:
        self.grace = 0
        if DUE.exists() and not self.sessions.count(BUSY, here=True):
            self.sleep()
        return GLib.SOURCE_REMOVE

    def watchful(self) -> bool:
        """Sleep waiting on Claude: not on a low battery, nor too hot with the lid shut, nor for ever."""
        try:
            held = time.time() - DUE.stat().st_mtime
        except OSError:
            self.check = 0
            return GLib.SOURCE_REMOVE
        temp = cpu_temp() if lid_closed() else None
        self.hot = self.hot + 1 if temp is not None and temp >= HOT_C else 0
        if held > HOLD_MAX_S or battery_low() or self.hot >= HOT_CHECKS:
            self.check = 0
            self.sleep()
            return GLib.SOURCE_REMOVE
        return GLib.SOURCE_CONTINUE

    def sleep(self) -> None:
        DUE.unlink(missing_ok=True)
        launch("mars-sleep")


def lock_line(busy: int) -> str:
    if not busy:
        return ""
    if busy == 1:
        return "Claude is still working · the laptop sleeps once it's done"
    return f"Claude is working on {busy} things · the laptop sleeps once they're done"


def battery_low() -> bool:
    for b in Path("/sys/class/power_supply").glob("BAT*"):
        try:
            if (b / "status").read_text().strip() == "Discharging" and int((b / "capacity").read_text()) < LOW:
                return True
        except (OSError, ValueError):
            pass
    return False


def lid_armed() -> bool:
    return LID_ARMED.exists()


def arm_lid(on: bool) -> None:
    try:
        if on:
            DIR.mkdir(parents=True, exist_ok=True)
            LID_ARMED.touch()
        else:
            LID_ARMED.unlink(missing_ok=True)
    except OSError:
        pass


def lid_closed() -> bool:
    for state in LID.glob("*/state"):
        try:
            return "closed" in state.read_text()
        except OSError:
            return False
    return False


def cpu_temp() -> float | None:
    """The CPU package's temperature in °C, or None where there's no such sensor."""
    for zone in Path("/sys/class/thermal").glob("thermal_zone*"):
        try:
            if (zone / "type").read_text().strip() == "x86_pkg_temp":
                return int((zone / "temp").read_text()) / 1000
        except (OSError, ValueError):
            pass
    return None
