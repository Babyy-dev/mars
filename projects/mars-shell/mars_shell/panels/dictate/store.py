"""mars-dictate's files, read and written for the Dictation window and the pill's Undo. No GTK.

They're mars-dictate's (projects/mars-dictate), in ~/.local/share/mars-dictate, plain text
on purpose (editable by hand); its daemon reads each again when it changes, so what's
written here counts from the next dictation:
  settings.json    {name: value} (mars_dictate/settings.py says what each does)
  words.tsv        heard <TAB> meant; heard lowercase (words.py)
  snippets.tsv     phrase <TAB> text, "\\n" for a line break; the phrase as words only (snippets.py)
  history.jsonl    {"t", "text", "app"} a line, oldest first; rewritten under history.lock (history.py)
A rewrite keeps the file's own comment lines and goes through a temporary file, so the
daemon never reads half of one.
"""

import fcntl
import json
import os
import re
import time
from contextlib import contextmanager
from pathlib import Path

DATA = Path(os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share") / "mars-dictate"
SETTINGS = DATA / "settings.json"
WORDS = DATA / "words.tsv"
SNIPPETS = DATA / "snippets.tsv"
HISTORY = DATA / "history.jsonl"
HISTORY_LOCK = DATA / "history.lock"
HISTORY_DAYS = 7  # mars_dictate/history.py's
# mars_dictate/settings.py's defaults, for before its daemon has written the file
DEFAULTS = {"live": True, "hands_free": True, "cleanup": True, "learn": True, "pill": True,
            "history": True, "unload_after": 30, "lower": "speakers"}


def _write(path: Path, text: str, private: bool = False) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(path.name + ".tmp")
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600 if private else 0o644)
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        f.write(text)
    tmp.replace(path)


def _lines(path: Path) -> list[str]:
    try:
        return path.read_text(encoding="utf-8").splitlines()
    except OSError:
        return []


# ── settings ──

def settings() -> dict:
    values = dict(DEFAULTS)
    try:
        for k, v in json.loads(SETTINGS.read_text(encoding="utf-8")).items():
            if k in DEFAULTS and type(v) is type(DEFAULTS[k]):
                values[k] = v
    except (OSError, ValueError, AttributeError):
        pass
    return values


def set_setting(key: str, value) -> None:
    values = settings()
    values[key] = value
    _write(SETTINGS, json.dumps(values, indent=2) + "\n")


# ── a table: words, snippets ──

def _table(path: Path) -> tuple[list[str], dict[str, str]]:
    """(its comment lines, {key: value})."""
    comments, table = [], {}
    for line in _lines(path):
        if line.startswith("#"):
            comments.append(line)
            continue
        key, _, value = line.partition("\t")
        if key.strip() and value:
            table[key.strip()] = value
    return comments, table


def _save_table(path: Path, comments: list[str], table: dict[str, str], header: list[str]) -> None:
    lines = (comments or header) + [f"{k}\t{v}" for k, v in sorted(table.items())]
    _write(path, "\n".join(lines) + "\n")


WORDS_HEADER = ["# mars-dictate: what's heard <TAB> what's meant. Learned from your fixes, or",
                "# added with `mars-dictate words add HEARD MEANT`. Edit freely."]
SNIPPETS_HEADER = ["# mars-dictate snippets: a phrase <TAB> the text it puts in (\\n: a line break).",
                   "# Say the phrase on its own. `mars-dictate snippets add PHRASE TEXT`, or edit here."]


def words() -> list[tuple[str, str]]:
    """[(heard, meant)], by what's meant."""
    _, table = _table(WORDS)
    return sorted(((h.lower(), m.strip()) for h, m in table.items() if m.strip()),
                  key=lambda e: e[1].lower())


def add_word(heard: str, meant: str) -> None:
    comments, table = _table(WORDS)
    table[heard.strip().lower()] = meant.strip()
    _save_table(WORDS, comments, table, WORDS_HEADER)


def forget_word(heard: str) -> bool:
    comments, table = _table(WORDS)
    key = heard.strip().lower()
    kept = {h: m for h, m in table.items() if h.lower() != key}
    if len(kept) == len(table):
        return False
    _save_table(WORDS, comments, kept, WORDS_HEADER)
    return True


def snippet_key(phrase: str) -> str:
    """A phrase as the daemon matches it: its words, lowercase (snippets.py's _key)."""
    return " ".join(re.findall(r"[\w']+", phrase.lower()))


def snippets() -> list[tuple[str, str]]:
    """[(phrase, text)], text with real line breaks."""
    _, table = _table(SNIPPETS)
    return sorted((snippet_key(p), t.replace("\\n", "\n")) for p, t in table.items() if snippet_key(p))


def add_snippet(phrase: str, text: str) -> None:
    comments, table = _table(SNIPPETS)
    table = {snippet_key(p): t for p, t in table.items()}
    table[snippet_key(phrase)] = text.replace("\n", "\\n")
    _save_table(SNIPPETS, comments, table, SNIPPETS_HEADER)


def forget_snippet(phrase: str) -> bool:
    comments, table = _table(SNIPPETS)
    key = snippet_key(phrase)
    kept = {p: t for p, t in table.items() if snippet_key(p) != key}
    if len(kept) == len(table):
        return False
    _save_table(SNIPPETS, comments, kept, SNIPPETS_HEADER)
    return True


# ── history ──

@contextmanager
def _history_locked():
    DATA.mkdir(parents=True, exist_ok=True)
    fd = os.open(HISTORY_LOCK, os.O_RDWR | os.O_CREAT, 0o600)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        yield
    finally:
        os.close(fd)


def _entries() -> list[dict]:
    out = []
    for line in _lines(HISTORY):
        try:
            entry = json.loads(line)
            out.append({"t": float(entry["t"]), "text": str(entry["text"]), "app": str(entry.get("app", ""))})
        except (ValueError, KeyError, TypeError):
            continue
    return out


def history() -> list[dict]:
    """The last HISTORY_DAYS of dictations, newest first: {"t", "text", "app"}."""
    cutoff = time.time() - HISTORY_DAYS * 86400
    return sorted((e for e in _entries() if e["t"] >= cutoff), key=lambda e: -e["t"])


def _rewrite_history(keep) -> None:
    with _history_locked():
        entries = [e for e in _entries() if keep(e)]
        _write(HISTORY, "".join(json.dumps(e, ensure_ascii=False) + "\n" for e in entries), private=True)


def forget_dictation(t: float) -> None:
    _rewrite_history(lambda e: abs(e["t"] - t) > 0.0005)


def clear_history() -> None:
    _rewrite_history(lambda e: False)
