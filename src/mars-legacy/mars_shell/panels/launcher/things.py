"""How the launcher finds settings and devices from words, without a fixed syntax. No GTK.

A query is read as nouns, verbs and maybe a number, in any order, with filler dropped:
"turn off the wifi", "wifi off" and "off wifi" are all {wifi} + off. A Thing is something
you can do, named for what it is now ("Turn Wi-Fi Off", not "toggle wifi"):

  - every noun must match its words (its title, and the words people use for it: "wifi",
    "wireless", "internet"); a verb alone finds it only if the verb is also one of its
    words ("mute", "pause", "lock")
  - a verb in the query keeps only Things that do that verb ("bluetooth off" drops
    "Connect AirPods"); a Thing marked `stated` says how something already is ("Wi-Fi Is
    Already On") and shows only when you ask for what's already the case
  - a number goes to a Thing that takes one ("brightness 40")

So you type whatever you'd call the thing, and the row says what Enter will do.
"""

import re
from dataclasses import dataclass, field
from typing import Callable

from .results import Result, Text, best

# word -> the verb it means
VERBS = {
    "on": "on", "enable": "on", "start": "on", "activate": "on",
    "off": "off", "disable": "off", "stop": "off", "deactivate": "off",
    "cancel": "off", "delete": "off", "remove": "off",
    "connect": "connect", "join": "connect", "pair": "connect",
    "disconnect": "disconnect", "leave": "disconnect", "unpair": "disconnect",
    "mute": "mute", "silence": "mute", "unmute": "unmute",
    "play": "play", "resume": "play", "pause": "pause",
    "next": "next", "skip": "next", "previous": "previous", "prev": "previous",
}
FILLER = {"turn", "switch", "set", "to", "the", "my", "a", "an", "please", "toggle", "use",
          "at", "of", "for", "it", "and", "change", "make", "put", "go"}
NUMBER = re.compile(r"^(\d{1,3})%?$")
WEIGHT = 1.03       # a setting matched as well as an app goes above it (it's what you named)
VERB_BONUS = 6      # the verb you typed is what it does
STATED_WEIGHT = 0.9


@dataclass
class Query:
    nouns: list[str]
    verbs: set[str]
    number: int | None


def parse(words: list[str]) -> Query:
    nouns, verbs, number = [], set(), None
    for w in words:
        if m := NUMBER.match(w):
            number = int(m.group(1))
        elif w in VERBS:
            verbs.add(VERBS[w])
        elif w not in FILLER:
            nouns.append(w)
    return Query(nouns, verbs, number)


@dataclass
class Thing:
    title: str
    kind: str                       # the row's right side: "Wi-Fi", "Sound", ...
    words: str                      # what people call it, besides its title
    run: Callable[[], None] | None = None
    glyph: str = ""
    sub: str = ""
    verbs: set = field(default_factory=set)  # what it does: {"off"}, {"connect"}
    stated: bool = False            # a statement of how things are: only for its verb
    weight: float = 1.0             # < 1: one of many (each network, each VPN country)
    level: Callable[[], int | None] | None = None  # takes a number: the value now (0-100)
    set_level: Callable[[int], None] | None = None
    confirm: str = ""               # Enter once arms it ("Restart now?"), again does it
    key: str = ""
    fields: list = field(init=False, repr=False, compare=False)  # title and words, ready for best()

    def __post_init__(self):
        self.fields = [(Text(self.title), 1.0), (Text(self.words), 0.97)]


def match(things: list[Thing], q: Query) -> list[Result]:
    if not q.nouns and not q.verbs:
        return []
    out = []
    for t in things:
        if q.verbs and t.verbs and not q.verbs & t.verbs:
            continue  # it does something else
        if t.stated and not q.verbs & t.verbs:
            continue  # "Wi-Fi Is Already On" only answers "wifi on"
        if q.number is not None and t.set_level is None and not q.nouns:
            continue
        # nouns must all be its; with none, the verb has to be its name ("mute", "pause")
        terms = q.nouns or sorted(q.verbs)
        # (no scattered letters: among a hundred VPN cities "dnd" finds "Dublin, Ireland")
        score = best(terms, t.fields, loose=False)
        if score is None:
            continue
        if q.verbs & t.verbs:
            score += VERB_BONUS
        score *= WEIGHT * t.weight * (STATED_WEIGHT if t.stated else 1.0)
        out.append(result(t, score, q.number))
    return out


def result(t: Thing, score: float, number: int | None) -> Result:
    title, run = t.title, t.run
    if t.set_level is not None:
        now = t.level() if t.level else None
        if number is not None:
            n = max(0, min(100, number))
            title = f"{t.title} {now}% → {n}%" if now is not None else f"{t.title} → {n}%"
            run = (lambda n=n: t.set_level(n))
        elif now is not None:
            title = f"{t.title} · {now}%"
    return Result(title=title, kind=t.kind, sub=t.sub, glyph=t.glyph, score=score,
                  run=run or (lambda: None), confirm=t.confirm, key=f"thing:{t.key or t.title}")
