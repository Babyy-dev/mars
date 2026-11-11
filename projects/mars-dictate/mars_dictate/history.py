"""What was dictated, for the Dictation window to show (copy one again, delete one).

~/.local/share/mars-dictate/history.jsonl, one {"t": unix time, "text": ..., "app": the
window it went to} per line, readable by the user alone. Kept HISTORY_DAYS, then dropped;
the settings' "history" off keeps nothing new. Only dictations that typed something go in;
the journal still gets timings only.

The window deletes entries by rewriting the file, so both sides take history.lock first.
"""
import fcntl
import json
import os
import time
from contextlib import contextmanager

from . import settings
from .paths import DATA

FILE = DATA / "history.jsonl"
LOCK = DATA / "history.lock"
HISTORY_DAYS = 7


@contextmanager
def locked():
    DATA.mkdir(parents=True, exist_ok=True)
    fd = os.open(LOCK, os.O_RDWR | os.O_CREAT, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def add(text, app=""):
    text = text.strip()
    if not text or not settings.get("history"):
        return
    line = json.dumps({"t": round(time.time(), 3), "text": text, "app": app}, ensure_ascii=False)
    with locked():
        _prune()
        fd = os.open(FILE, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
        with os.fdopen(fd, "a", encoding="utf-8") as f:
            f.write(line + "\n")


def _prune():
    """Drops what's older than HISTORY_DAYS (under the lock). Reads only the first line when
    nothing is due."""
    cutoff = time.time() - HISTORY_DAYS * 86400
    try:
        with open(FILE, encoding="utf-8") as f:
            first = f.readline()
            if not first or _time(first) >= cutoff:
                return
            keep = [line for line in [first, *f] if _time(line) >= cutoff]
    except OSError:
        return
    tmp = FILE.with_suffix(".tmp")
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        f.writelines(keep)
    tmp.replace(FILE)


def _time(line):
    try:
        return float(json.loads(line)["t"])
    except (ValueError, KeyError, TypeError):
        return 0.0


def prune():
    """Drops what's older than HISTORY_DAYS (the daemon, as it starts)."""
    try:
        with locked():
            _prune()
    except OSError:
        pass
