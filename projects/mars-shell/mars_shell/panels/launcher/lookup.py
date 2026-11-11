"""The launcher's look-ups over the network, run on a thread a moment after typing stops
(slow(): a list of results, or nothing). No GTK.

  :def word            its definitions (dictionaryapi.dev); Enter copies one
  :de good morning     translated into a language (its code), from whatever it's in
  :en>fr good morning  from one language into another
"""

import functools
import json
import re
import urllib.error
import urllib.parse
import urllib.request

from mars_shell.shared.spawn import copy

from .results import Result

DEFINE_PREFIX = ":def"
TIMEOUT = 4  # s
TRIES = 3
SHOWN = 6    # definitions
GLYPH_DEFINE = "\uf02d"         # a book
GLYPH_TRANSLATE = "\U000F05CA"  # a translation
# ":de text", ":en>de text", ":zh-CN text"; ":sh" and ":def" are other sources'
TRANSLATE = re.compile(r"^:(?:([a-z]{2,3}(?:-[A-Za-z]{2,4})?)>)?([a-z]{2,3}(?:-[A-Za-z]{2,4})?)\s+(.+)$")
DEFINE_URL = "https://api.dictionaryapi.dev/api/v2/entries/en/{}"
TRANSLATE_URL = "https://translate.googleapis.com/translate_a/single?client=gtx&sl={}&tl={}&dt=t&q={}"
# the same service through another client, rate-limited apart: asked when the first says 429
FALLBACK_URL = "https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl={}&tl={}&q={}"
HEADERS = {"User-Agent": "mars-shell launcher"}


def prefixed(text: str) -> bool:
    return text.startswith(DEFINE_PREFIX + " ") or bool(translation(text))


def translation(text: str):
    m = TRANSLATE.match(text)
    if not m or m.group(2) in ("sh", "def"):
        return None
    return m.group(1) or "auto", m.group(2), m.group(3).strip()


def get(url: str):
    """The JSON at url. A server error is tried again (dictionaryapi.dev answers about one
    request in three with a 502, then the same request with a 200)."""
    for attempt in range(TRIES):
        try:
            req = urllib.request.Request(url, headers=HEADERS)
            with urllib.request.urlopen(req, timeout=TIMEOUT) as r:
                return json.loads(r.read().decode())
        except urllib.error.HTTPError as e:
            if e.code < 500 or attempt == TRIES - 1:
                raise


def slow(text: str) -> list[Result]:
    try:
        if text.startswith(DEFINE_PREFIX + " "):
            return define(text[len(DEFINE_PREFIX):].strip())
        if t := translation(text):
            return translate(*t)
    except urllib.error.HTTPError as e:
        if e.code == 404 and text.startswith(DEFINE_PREFIX):
            return [note("No definition found", "")]
        return [note("Couldn't look that up", f"HTTP {e.code}")]
    except (OSError, ValueError) as e:
        return [note("Couldn't look that up", str(getattr(e, "reason", e)))]
    return []


def note(title: str, sub: str) -> Result:
    return Result(title=title, sub=sub, kind="", glyph="", score=100, run=lambda: None, key="note")


@functools.lru_cache(maxsize=64)  # (a failed look-up isn't kept: an exception doesn't cache)
def entries(word: str) -> list:
    return get(DEFINE_URL.format(urllib.parse.quote(word)))


def define(word: str) -> list[Result]:
    if not word:
        return []
    out = []
    for entry in entries(word):
        for meaning in entry.get("meanings", []):
            for d in meaning.get("definitions", []):
                text = d.get("definition", "")
                if text:
                    out.append(Result(title=text, kind=meaning.get("partOfSpeech", "").title(),
                                      sub=d.get("example", ""), glyph=GLYPH_DEFINE, prose=True,
                                      score=100 - len(out), run=lambda t=text: copy(t),
                                      key=f"def:{len(out)}"))
    return out[:SHOWN]


def translate(source: str, target: str, text: str) -> list[Result]:
    translated, found = translated_text(source, target, text)
    if not translated:
        return []
    return [Result(title=translated, kind="Translation", sub=f"{found} → {target}",
                   glyph=GLYPH_TRANSLATE, score=100, run=lambda: copy(translated), prose=True,
                   key="translate")]


@functools.lru_cache(maxsize=64)  # typing back to an earlier query doesn't ask again
def translated_text(source: str, target: str, text: str) -> tuple[str, str]:
    """(the translation, the language it was found to be in)."""
    q = urllib.parse.quote(text)
    try:
        data = get(TRANSLATE_URL.format(source, target, q))
    except urllib.error.HTTPError as e:
        if e.code != 429:
            raise
        # ["texto"] with a source given, [["texto", "en"]] with auto
        first = get(FALLBACK_URL.format(source, target, q))[0]
        return (first[0], first[1]) if isinstance(first, list) else (first, source)
    translated = "".join(part[0] for part in data[0] if part and part[0])
    found = data[2] if len(data) > 2 and isinstance(data[2], str) else source
    return translated, found
