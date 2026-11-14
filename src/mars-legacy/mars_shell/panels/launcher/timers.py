"""Timers and reminders: the launcher's rows for them, and what keeps and rings them. No GTK.

Each one is a systemd user timer (mars-timer-ID.timer, made with systemd-run), so nothing
of ours runs while it waits. It's set for a wall-clock time (OnCalendar), so a laptop that
slept through it rings on waking, late, and says so. ~/.local/state/mars/timers.json lists
the ones not yet rung: systemd forgets them at a reboot, and the host sets them again at
its next start (rearm), ringing any that came due while it was off.

Ringing (`python -m mars_shell.panels.launcher ring ID`, what the timer runs): a critical
notification (Do Not Disturb lets it through, and it stays until dismissed) with Snooze,
and the alarm sound once.
"""

import fcntl
import json
import os
import subprocess
import sys
import threading
import time
from contextlib import contextmanager
from pathlib import Path

from mars_shell.shared.spawn import launch

from .results import Result
from .things import Thing
from .when import When, day_text, left_text, length_text, read

STATE = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state")) / "mars" / "timers.json"
UNIT = "mars-timer-"
ROOT = str(Path(__file__).resolve().parents[3])  # what PYTHONPATH needs for mars_shell
SOUND = "/usr/share/sounds/freedesktop/stereo/alarm-clock-elapsed.oga"
SNOOZE = 5 * 60
LATE = 60           # s past due: it says when it was due
GLYPH_TIMER = "\U000F051B"     # a stopwatch
GLYPH_REMINDER = "\U000F009E"  # a bell, ringing
ASKED_SCORE = 120   # "timer 10m", "remind me ...": above everything
SCORE = 95          # "tea 10m": above a near match, under an app named exactly
WORDS = "timer timers reminder reminders alarm alarms countdown"

NAMES = {"timer": "Timer", "reminder": "Reminder", "alarm": "Alarm"}


# ── the launcher's rows ──

def results(text: str, converting: bool = False) -> list[Result]:
    """The timer or reminder the query asks for, said back before Enter sets it.
    converting: it reads as a conversion too ("5 m to ft": a length, but not a timer)."""
    w = read(text)
    if w is None:
        return none_set(text)
    if converting and not w.asked and len(w.label.split()) < 2:
        return []
    now = time.time()
    if w.kind == "timer":
        title = w.label or f"{length_text(w.length)} timer"
        rings = rings_text(w.due, now)
        sub = f"{length_text(w.length)} · rings {rings}" if w.label else f"Rings {rings}"
    else:
        title = w.label or NAMES[w.kind]
        sub = f"{day_text(w.due, now)} · in {length_text(w.due - now)}"
    return [Result(title=title, sub=sub, kind=NAMES[w.kind], score=ASKED_SCORE if w.asked else SCORE,
                   glyph=GLYPH_TIMER if w.kind == "timer" else GLYPH_REMINDER,
                   run=lambda: start(w), key="timer:new")]


def none_set(text: str) -> list[Result]:
    """ "timers" with none set: says so, and how to set one, rather than offering to search
    the web for "timers" (Enter does nothing: key "note")."""
    words = text.lower().split()
    if not words or not set(words) <= set(WORDS.split()) or load():
        return []
    return [Result(title="No Timers or Reminders Set", kind="Timer", glyph=GLYPH_TIMER, score=SCORE,
                   sub="Type one to set it: tea 10m, timer 25, dentist tomorrow 9am",
                   run=lambda: None, key="note")]


def things() -> list[Thing]:
    """The ones set and not yet rung: "timers" lists them, "cancel tea" finds one."""
    now = time.time()
    out = []
    for e in sorted(load(), key=lambda e: e["due"]):
        name = title(e)
        sub = f"{left_text(max(0, e['due'] - now))} left · rings {rings_text(e['due'], now)}"
        out.append(Thing(title=name, kind=NAMES[e["kind"]], words=WORDS, sub=sub,
                         glyph=GLYPH_TIMER if e["kind"] == "timer" else GLYPH_REMINDER,
                         verbs={"off"}, run=lambda tid=e["id"]: cancel(tid),
                         confirm=f"Cancel {name}? Enter again to cancel it", key=f"timer:{e['id']}"))
    return out


def title(e: dict) -> str:
    """What one is called: its label, or "10 min timer", "Reminder"."""
    return e["label"] or (f"{length_text(e['length'])} timer" if e["kind"] == "timer" else NAMES[e["kind"]])


def rings_text(due: float, now: float) -> str:
    """at 17:42, tomorrow at 09:00, friday at 15:00."""
    text = day_text(due, now)
    return text.removeprefix("Today ").replace("Tomorrow", "tomorrow")


# ── keeping them ──

@contextmanager
def entries():
    """The list, to change: locked against a ringing timer changing it too."""
    STATE.parent.mkdir(parents=True, exist_ok=True)
    with open(STATE, "a+") as f:
        fcntl.flock(f, fcntl.LOCK_EX)
        f.seek(0)
        try:
            items = json.loads(f.read() or "[]")
        except ValueError:
            items = []
        yield items
        f.seek(0)
        f.truncate()
        f.write(json.dumps(items))


def load() -> list[dict]:
    try:
        return json.loads(STATE.read_text())
    except (OSError, ValueError):
        return []


def add(w: When) -> dict:
    # a length counts from now (Enter), not from when it was typed
    due = time.time() + w.length if w.length else w.due
    entry = {"id": f"{int(time.time() * 1000):x}", "due": due, "kind": w.kind,
             "label": w.label, "length": w.length, "set": time.time()}
    with entries() as items:
        items.append(entry)
    return entry


def start(w: When) -> None:
    """Set it (Enter on its row). systemd-run takes ~30 ms: off the main loop."""
    threading.Thread(target=arm, args=(add(w),), name="timer-arm", daemon=True).start()


def arm(entry: dict) -> bool:
    """Its systemd timer, for its wall-clock time (one past due rings in a second)."""
    due = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(max(entry["due"], time.time() + 1)))
    name = entry["label"] or NAMES[entry["kind"]]
    done = subprocess.run(
        ["systemd-run", "--user", "--quiet", "--collect", f"--unit={UNIT}{entry['id']}",
         f"--description={NAMES[entry['kind']]}: {name}", f"--on-calendar={due}",
         "--timer-property=AccuracySec=1s", f"--setenv=PYTHONPATH={ROOT}",
         "--", sys.executable, "-m", "mars_shell.panels.launcher", "ring", entry["id"]],
        capture_output=True, text=True)
    if done.returncode:
        print(f"launcher: couldn't set {name}: {done.stderr.strip()}", file=sys.stderr)
        launch("notify-send", "-a", NAMES[entry["kind"]], f"Couldn't set {name}", done.stderr.strip())
    return done.returncode == 0


def cancel(tid: str) -> None:
    with entries() as items:
        items[:] = [e for e in items if e["id"] != tid]
    launch("systemctl", "--user", "stop", f"{UNIT}{tid}.timer")


def rearm() -> None:
    """At the host's start: set again the ones systemd forgot (a reboot)."""
    pending = load()
    if not pending:
        return
    listed = subprocess.run(["systemctl", "--user", "list-units", "--all", "--plain", "--no-legend",
                             f"{UNIT}*.timer"], capture_output=True, text=True).stdout
    alive = {line.split()[0] for line in listed.splitlines() if line.strip()}
    for entry in pending:
        if f"{UNIT}{entry['id']}.timer" not in alive:
            arm(entry)


# ── ringing ──

def ring(tid: str) -> None:
    """What the timer runs: take it off the list, show it, sound it."""
    with entries() as items:
        entry = next((e for e in items if e["id"] == tid), None)
        items[:] = [e for e in items if e["id"] != tid]
    if entry is None:
        return  # cancelled as it came due
    kind = NAMES[entry["kind"]]
    name = title(entry)
    late = time.time() - entry["due"] > LATE
    if late:
        body = f"Was due {rings_text(entry['due'], time.time())}"
    elif entry["kind"] == "timer":
        body = f"{length_text(entry['length'])} timer, set at {time.strftime('%H:%M', time.localtime(entry['set']))}"
    else:
        body = time.strftime("%H:%M", time.localtime(entry["due"]))
    subprocess.Popen(["pw-play", SOUND], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    # the wait for Snooze is notify-send's alone (a shell and it, not this Python)
    snooze = [sys.executable, "-m", "mars_shell.panels.launcher", "snooze", entry["kind"], entry["label"]]
    script = ('a=$(notify-send --wait -u critical -a "$1" -i alarm-symbolic '
              '-A snooze="Snooze 5 min" -- "$2" "$3"); [ "$a" = snooze ] || exit 0; shift 3; exec "$@"')
    os.execvp("sh", ["sh", "-c", script, "ring", kind, name, body, *snooze])


def snooze(kind: str, label: str) -> None:
    arm(add(When(due=time.time() + SNOOZE, kind=kind, label=label,
                 length=SNOOZE if kind == "timer" else 0)))
