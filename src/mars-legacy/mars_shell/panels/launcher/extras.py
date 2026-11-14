"""The launcher's smaller sources, each answering as you type. No GTK.

  ?query          search the web (Google, DuckDuckGo, YouTube); with no other match,
                  any query offers it at the bottom
  :sh command     run a command (Shift+Enter: in a terminal that stays open)
  #88c0d0         a color: its swatch, Enter copies the hex, Shift+Enter rgb()
  arrow, degree   a symbol by its Unicode name (Enter copies it)
"""

import colorsys
import os
import re
import unicodedata
import urllib.parse

from mars_shell.shared.spawn import copy, launch

from .results import WORD, Result

WEB_PREFIX, SHELL_PREFIX = "?", ":sh"
ENGINES = (("Google", "https://www.google.com/search?q={}", "\uf1a0"),
           ("DuckDuckGo", "https://duckduckgo.com/?q={}", "\uf002"),
           ("YouTube", "https://www.youtube.com/results?search_query={}", "\uf16a"))
GLYPH_SHELL = "\uf120"
WEB_FALLBACK = 1     # score: the last row, under anything that matched
SYMBOL_WEIGHT = 0.6  # a symbol ranks under an app matched as well
SYMBOLS_SHOWN = 3
SYMBOL_MIN = 3       # letters typed before symbols are looked up (fewer: every arrow)
# where the symbols worth typing live (not letters of other scripts, not emoji: the emoji
# picker has those)
SYMBOL_RANGES = ((0x00A1, 0x00BF), (0x00D7, 0x00D7), (0x00F7, 0x00F7), (0x0391, 0x03C9),
                 (0x2010, 0x205E), (0x2070, 0x209C), (0x20A0, 0x20C0), (0x2100, 0x214F),
                 (0x2150, 0x218B), (0x2190, 0x23FF), (0x2460, 0x24FF), (0x25A0, 0x27BF),
                 (0x27C0, 0x27EF), (0x27F0, 0x27FF), (0x2900, 0x2AFF), (0x2B00, 0x2BFF))
HEX = re.compile(r"^#?([0-9a-fA-F]{6}|[0-9a-fA-F]{3})$")
RGB = re.compile(r"^rgba?\(\s*(\d{1,3})\s*,?\s*(\d{1,3})\s*,?\s*(\d{1,3})")

_symbols = None  # [(char, name)], built on first use (~5 ms)
_last: tuple[tuple[str, ...], list] = ((), [])  # the words last looked up, and every symbol they matched


def prefixed(text: str) -> bool:
    """A query only its prefix's source answers."""
    return text.startswith(WEB_PREFIX) or text.startswith(SHELL_PREFIX + " ")


def results(text: str, words: list[str], others: int) -> list[Result]:
    """others: how many results the other sources found (the web fallback shows with none)."""
    if text.startswith(WEB_PREFIX):
        return web(text[1:].strip(), score=100)
    if text.startswith(SHELL_PREFIX + " "):
        return shell(text[len(SHELL_PREFIX):].strip())
    out = color(text.strip()) + symbols(words)
    if not others and not out and text.strip():
        out += web(text.strip(), score=WEB_FALLBACK)[:1]
    return out


# ── web ──

def web(query: str, score: float) -> list[Result]:
    if not query:
        return []
    out = []
    for i, (name, url, glyph) in enumerate(ENGINES):
        link = url.format(urllib.parse.quote_plus(query))
        out.append(Result(title=query, sub=f"Search {name}", kind="Web", glyph=glyph,
                          score=score - i, key=f"web:{name}",
                          run=lambda link=link: launch("xdg-open", link, app=True)))
    return out


# ── shell ──

def shell(command: str) -> list[Result]:
    if not command:
        return []
    sh = os.environ.get("SHELL", "/bin/sh")
    term = os.environ.get("TERMINAL", "ghostty")
    return [Result(title=command, kind="Shell", glyph=GLYPH_SHELL, score=100, key="shell",
                   run=lambda: launch(sh, "-c", command, app=True),  # (its own scope, not the host's)
                   alt=lambda: launch(term, "-e", sh, "-c", f"{command}; exec {sh}", app=True),
                   alt_hint="in a terminal")]


# ── colors ──

def color(text: str) -> list[Result]:
    if m := HEX.match(text):
        h = m.group(1)
        if len(h) == 3:
            h = "".join(c * 2 for c in h)
        r, g, b = (int(h[i:i + 2], 16) for i in (0, 2, 4))
    elif m := RGB.match(text.lower()):
        r, g, b = (min(255, int(v)) for v in m.groups())
    else:
        return []
    hexa = f"#{r:02x}{g:02x}{b:02x}"
    rgb = f"rgb({r}, {g}, {b})"
    hue, light, sat = colorsys.rgb_to_hls(r / 255, g / 255, b / 255)
    hsl = f"hsl({hue * 360:.0f}, {sat * 100:.0f}%, {light * 100:.0f}%)"
    return [Result(title=hexa, sub=f"{rgb} · {hsl}", kind="Color", swatch=hexa, score=110,
                   run=lambda: copy(hexa), key="color",
                   alt=lambda: copy(rgb), alt_hint="copy rgb()")]


# ── symbols ──

def symbol_table() -> list[tuple[str, str]]:
    """[(char, " name with spaces")]: a leading space, so " arr" finds a word's start."""
    global _symbols
    if _symbols is None:
        _symbols = [(chr(c), " " + name.lower().replace("-", " ")) for lo, hi in SYMBOL_RANGES
                    for c in range(lo, hi + 1) if (name := unicodedata.name(chr(c), ""))]
    return _symbols


def symbols(words: list[str]) -> list[Result]:
    global _last
    if sum(len(w) for w in words) < SYMBOL_MIN:
        return []
    starts = [" " + w for w in words]  # every word must start a word of the name
    # typing on (a letter more, a word more) can only narrow what the last keystroke found
    last_words, last_found = _last
    pool = last_found if narrows(words, last_words) else symbol_table()
    found = [(char, name) for char, name in pool if all(st in name for st in starts)]
    _last = (tuple(words), found)
    ranked = sorted((len(name), char, name.strip()) for char, name in found)  # shorter names first
    score = WORD * SYMBOL_WEIGHT
    return [Result(title=name.title(), kind="Symbol", glyph=char, score=score - i * 0.01,
                   sub=f"U+{ord(char):04X}", run=lambda char=char: copy(char),
                   key=f"sym:{char}")
            for i, (_n, char, name) in enumerate(ranked[:SYMBOLS_SHOWN])]


def narrows(words: list[str], last: tuple[str, ...]) -> bool:
    """Whether every name matching words matched last too: each of last's words begins the
    word in its place."""
    return bool(last) and len(words) >= len(last) and all(w.startswith(l) for w, l in zip(words, last))
