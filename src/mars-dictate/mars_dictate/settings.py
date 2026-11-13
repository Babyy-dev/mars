"""The user's choices: ~/.local/share/mars-dictate/settings.json, written by the Dictation
window (mars-shell's panels/dictate/window.py) or by hand. Read again whenever the file
changes, so a change counts from the next dictation, with no restart.

  live          type into the field while you talk (off: everything at key up)
  hands_free    a double-tap keeps it listening until the next press
  cleanup       the cleanup model for corrections and lists ("no, six"); off, plain
                rules only, and its 2.3 GB is never loaded
  learn         learn a misheard word from your fix right after a dictation (Ctrl+Alt +
                the key still learns one on purpose)
  pill          the dictation pill; off, the plain OSD line
  history       keep what you dictate for HISTORY_DAYS (history.py)
  unload_after  minutes unused before speech to text leaves memory; 0, never
  lower         other sound while you talk (lower.py): "speakers" (only when it plays
                out loud), "always" or "never"
"""
import json
import threading

from .paths import DATA

FILE = DATA / "settings.json"
DEFAULTS = {"live": True, "hands_free": True, "cleanup": True, "learn": True, "pill": True,
            "history": True, "unload_after": 30, "lower": "speakers"}

_lock = threading.Lock()
_seen = (None, dict(DEFAULTS))  # (the file's mtime, its values)


def get(key):
    global _seen
    try:
        mtime = FILE.stat().st_mtime_ns
    except OSError:
        mtime = None
    with _lock:
        if mtime != _seen[0]:
            values = dict(DEFAULTS)
            try:
                for k, v in json.loads(FILE.read_text(encoding="utf-8")).items():
                    if k in DEFAULTS and type(v) is type(DEFAULTS[k]):
                        values[k] = v
            except (OSError, ValueError, AttributeError):
                pass  # missing or half-written: the defaults
            _seen = (mtime, values)
        return _seen[1][key]


def ensure():
    """Writes the file with the defaults if there's none, so the window and a hand edit
    start from them."""
    if not FILE.exists():
        FILE.parent.mkdir(parents=True, exist_ok=True)
        FILE.write_text(json.dumps(DEFAULTS, indent=2) + "\n", encoding="utf-8")
