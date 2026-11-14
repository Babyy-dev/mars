"""Claude at work keeps the laptop awake: the idle sleep waits until it's done. No GTK.

While any session works, $XDG_RUNTIME_DIR/mars-shell/claude-busy holds a line saying so,
which the lock screen shows (hyprlock.conf) and mars-idle-sleep reads: at the end of
hypridle's timeouts it sleeps only if the file isn't there, else it leaves sleep-due. Once
the last session is done and sleep is due (you're still away), this sleeps the laptop,
GRACE_S later. A battery running low, or a hold longer than HOLD_MAX_S, sleeps it anyway.
Coming back (any input) clears sleep-due: nothing happens.

Only sessions on this machine count: one on another (over Remote-SSH) works on while
this one sleeps.

Only the idle sleep waits: the lid, the power key and Sleep in the session panel don't
ask (a closed lid in a bag must sleep)."""

import os
import time
from pathlib import Path

from gi.repository import Gio, GLib

from mars_shell.shared.spawn import launch

from .sessions import BUSY, Sessions

DIR = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}") / "mars-shell"
BUSY_FILE = DIR / "claude-busy"
DUE = DIR / "sleep-due"
GRACE_S = 60           # done, still away: sleep this long after
CHECK_S = 5 * 60       # while sleep waits: how often the battery is looked at
HOLD_MAX_S = 3 * 3600  # the longest sleep waits for Claude
LOW = 15               # % on battery: sleep anyway


class Awake:
    def __init__(self, sessions: Sessions):
        self.sessions = sessions
        self.line = None
        self.grace = 0
        self.check = 0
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
        """Sleep waiting on Claude: not on a low battery, nor for ever."""
        try:
            held = time.time() - DUE.stat().st_mtime
        except OSError:
            self.check = 0
            return GLib.SOURCE_REMOVE
        if held > HOLD_MAX_S or battery_low():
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
