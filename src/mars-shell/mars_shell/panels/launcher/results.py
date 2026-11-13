"""What every source hands the launcher (a Result), and how text is matched. No GTK."""

from dataclasses import dataclass, field
from typing import Callable

# how well a query word matches a piece of text, best first
EXACT, PREFIX, WORD, INITIALS, INSIDE, SCATTERED = 100, 90, 78, 72, 55, 35


@dataclass
class Result:
    title: str
    kind: str                         # shown at the row's right: "Application", "Window", ...
    run: Callable[[], None]           # Enter
    score: float = 0.0                # higher first
    sub: str = ""                     # a second line, quieter
    gicon: object = None              # a Gio.Icon (an app's), or...
    glyph: str = ""                   # ...a Nerd Font glyph
    swatch: str = ""                  # ...a color to show (a #rrggbb the query is)
    confirm: str = ""                 # Enter once shows this ("Restart now? ..."), again does it
    running: bool = False             # an app with a window open (a dot under its icon)
    prose: bool = False               # the title is a sentence (a definition): wrapped, not bold
    alt: Callable[[], None] | None = None  # Shift+Enter, if it does something else
    alt_hint: str = ""                # what Shift+Enter does, shown at the row's right
    key: str = field(default="")      # stable identity (keeps the selection across updates)


class Text:
    """A piece of text ready to be scored: lowercased, split into words, its initials. A
    source builds these once (when it loads) rather than on every keystroke for every
    candidate, which is otherwise where a search's time goes."""

    __slots__ = ("lower", "words", "initials")

    def __init__(self, text: str):
        self.lower = t = text.lower()
        self.words = t.replace("-", " ").replace("_", " ").replace(".", " ").split()
        self.initials = "".join(w[0] for w in self.words)


def text_score(word: str, text: "str | Text", loose: bool = True) -> int | None:
    """How well one lowercase query word matches text: EXACT .. SCATTERED, None if not
    (loose=False: not scattered letters, for text that isn't a name: keywords...)."""
    t = text if isinstance(text, Text) else Text(text)
    if not word or not t.lower:
        return None
    if t.lower == word:
        return EXACT
    if t.lower.startswith(word):
        return PREFIX
    if any(w.startswith(word) for w in t.words):
        return WORD
    if len(word) > 1 and t.initials.startswith(word):
        return INITIALS  # "vsc": Visual Studio Code
    if word in t.lower:
        return INSIDE
    if loose and len(word) > 2 and scattered(word, t.lower):
        return SCATTERED  # "frfx": firefox
    return None


def scattered(word: str, text: str) -> bool:
    """Every letter of word, in order, in text, starting at the start of one of its words
    ("frfx": firefox; but "fire" isn't in "libreoffice writer")."""
    for start in range(len(text)):
        if text[start] != word[0] or (start and text[start - 1].isalnum()):
            continue
        i = 0
        for ch in text[start:]:
            if ch == word[i]:
                i += 1
                if i == len(word):
                    return True
        return False  # the first word start that fits is as good as any later one
    return False


def best(words: list[str], fields: "list[tuple[str | Text, float]]", loose: bool = True) -> float | None:
    """The score of a query (every word must match one of the fields, weighted) or None:
    the mean over its words, so "fire" and "fire fox" score alike on Firefox. Scattered
    letters count only in the first field (the name)."""
    total = 0.0
    for word in words:
        scores = [s * weight for i, (text, weight) in enumerate(fields)
                  if (s := text_score(word, text, loose=loose and i == 0)) is not None]
        if not scores:
            return None
        total += max(scores)
    return total / len(words)
