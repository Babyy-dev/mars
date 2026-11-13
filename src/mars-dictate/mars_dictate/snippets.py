"""Snippets: say a short phrase on its own ("my email") and a saved text goes in instead
(the address).

A snippet is used when a whole sentence is its phrase, nothing more: "My email." is the
snippet, "My email is broken." is a sentence. Punctuation and capitals don't matter.

Kept in ~/.local/share/mars-dictate/snippets.tsv, one "phrase<TAB>text" per line, the text
with "\\n" for a line break. Per person, not in the repo; read again when it changes (the
Dictation window edits it too). `mars-dictate snippets` lists them,
`snippets add PHRASE TEXT` and `snippets forget PHRASE` change them.
"""
import re
import threading

from .paths import DATA

FILE = DATA / "snippets.tsv"

_lock = threading.Lock()
_table = None
_mtime = None  # the file's, when _table was read: a change (the Dictation window, a hand edit) reads it again


def _key(text):
    return " ".join(re.findall(r"[\w']+", text.lower()))


def _mtime_now():
    try:
        return FILE.stat().st_mtime_ns
    except OSError:
        return None


def _stale():
    return _table is None or _mtime_now() != _mtime


def _load():
    global _table, _mtime
    _mtime = _mtime_now()
    _table = {}
    try:
        for line in FILE.read_text(encoding="utf-8").splitlines():
            phrase, _, text = line.partition("\t")
            if phrase.strip() and text and not line.startswith("#"):
                _table[_key(phrase)] = text.replace("\\n", "\n")
    except OSError:
        pass


def entries():
    with _lock:
        if _stale():
            _load()
        return dict(_table)


def match(sentence):
    """The snippet's text if sentence is just a snippet's phrase, else None."""
    key = _key(sentence)
    return entries().get(key) if key else None


def _save(table):
    global _table
    FILE.parent.mkdir(parents=True, exist_ok=True)
    lines = ["# mars-dictate snippets: a phrase <TAB> the text it puts in (\\n: a line break).",
             "# Say the phrase on its own. `mars-dictate snippets add PHRASE TEXT`, or edit here."]
    lines += [f"{p}\t{t.replace(chr(10), chr(92) + 'n')}" for p, t in sorted(table.items())]
    tmp = FILE.with_suffix(".tmp")
    tmp.write_text("\n".join(lines) + "\n", encoding="utf-8")
    tmp.replace(FILE)
    _table = None


def add(phrase, text):
    key = _key(phrase)
    if not key:
        raise ValueError("a snippet's phrase needs words")
    with _lock:
        if _stale():
            _load()
        _save({**_table, key: text})


def forget(phrase):
    key = _key(phrase)
    with _lock:
        if _stale():
            _load()
        if key not in _table:
            return False
        _save({p: t for p, t in _table.items() if p != key})
        return True
