#!/usr/bin/env python3

import json
import random
import sys
import tempfile
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")
REPO = HERE.parents[3]

from mars_shell.panels.emoji import data, grid
from mars_shell.panels.inbox.chat import compose

data.DATA = REPO / "mars/.local/share/mars/data/emoji.tsv"
data.KAOMOJI_DATA = REPO / "mars/.local/share/mars/data/kaomoji.tsv"
R = random.Random(20261115)
NOW = 1_794_700_000.0
OUT = []


class Clock:
    @staticmethod
    def time():
        return NOW


data.time = Clock
grid.time = Clock
compose.time = Clock

EMOJI = data.load_emoji()
KAO = data.load_kaomoji()
BY_BASE = {e.base: e for e in EMOJI}
BY_NORM = {data.norm(e.base): e for e in EMOJI}

QUERIES = ["", "cat", "Cat Face", "smile", "smi", "heart", "red heart", "fire", "thumbs", "thumbs up", "flag",
           "flag: india", "in", "a", "zz", "face-with", "face, tears", ":joy:", "  ", "hand", "ok", "100", "dog", "sun",
           "moon", "x", "é", "ÉCLAIR", "people", "smileys", "food", "symbols", "nope-not-here", "tear", "eyes", "laugh",
           "happy", "sad", "shrug", "table", "music", "bear", "kiss", "wave", "star", "check", "keycap", "1", "#"]
QUERIES += [R.choice(EMOJI).name.split()[0][: R.randint(1, 6)] for _ in range(40)]
QUERIES += [" ".join(R.choice(EMOJI).name.split()[:2]) for _ in range(20)]


def state_of(uses, tones):
    return {"uses": uses, "tones": tones}


def make_state():
    uses = {}
    for e in R.sample(EMOJI, 45):
        uses[e.base] = sorted(NOW - R.uniform(0, 30 * 86400) for _ in range(R.randint(1, 25)))[-20:]
    uses["🫆"] = [NOW - 10]
    uses["not-an-emoji"] = [NOW]
    tones = {e.base: R.randint(1, 5) for e in R.sample([e for e in EMOJI if e.tones], 15)}
    return state_of(uses, tones)


def panel(state, tab, query, kitchen=None, base=None):
    p = SimpleNamespace(query=data.words(query), tab=tab, kaomoji=KAO, kitchen=kitchen, kitchen_base=base,
                        emoji=EMOJI, by_base=BY_BASE, by_norm=BY_NORM, state=state)
    p.frequent = lambda: grid.Grid.frequent(p)
    return p


def item(x):
    if isinstance(x, data.Emoji):
        return x.base
    if isinstance(x, data.Kao):
        return x.text
    return {"partner": x.partner.base, "path": x.path, "name": x.name}


def kitchen_table():
    some = R.sample(EMOJI, 40)
    table = {}
    for e in some:
        partners = R.sample(EMOJI, R.randint(0, 12))
        parts = [f"{data.norm(p.base)}=u{ord(e.base[0]):x}/u{ord(e.base[0]):x}_u{ord(p.base[0]):x}" for p in partners]
        if R.random() < 0.3:
            parts.append("🦄🦄=bogus/path")
        table[data.norm(e.base)] = " ".join(parts).encode()
    return table


def main():
    for s in QUERIES + ["Flag: United-States", "a:b,c-d", " x y", "İstanbul", "ΣΑΣ", "ǅ"]:
        OUT.append({"case": "words", "text": s, "out": data.words(s)})
    for q in QUERIES:
        terms = data.words(q)
        for e in R.sample(EMOJI, 25) + [BY_BASE.get("🐱"), BY_BASE.get("😀")]:
            if e:
                OUT.append({"case": "score", "emoji": e.base, "terms": terms, "out": data.score(e, terms)})
    for _ in range(60):
        stamps = [NOW - R.uniform(-100, 90 * 86400) for _ in range(R.randint(0, 20))]
        OUT.append({"case": "frecency", "stamps": stamps, "now": NOW, "out": data.frecency(stamps, NOW)})

    tmp = Path(tempfile.mkdtemp())
    for raw in ['{"uses": {"😀": [1, 2.5, "3"]}, "tones": {"👋": 3, "👍": 0, "👌": 6, "✌️": "2"}}',
                '{"recent": ["😀", "🐱", "🔥"], "uses": {"🐱": [5]}}', "", "not json", "[]",
                json.dumps({"uses": {"x": list(range(30))}, "tones": {}}),
                json.dumps({"uses": {"x": "nope", "y": [1]}, "tones": {"z": 2.9}})]:
        f = tmp / "emoji.json"
        f.write_text(raw)
        data.STATE = f
        try:
            out = data.load_state()
        except Exception as e:
            out = {"raised": type(e).__name__}
        OUT.append({"case": "state", "raw": raw, "now": NOW, "out": out})

    tabs = ["frequent", "all"] + [g for g, _, _ in data.GROUPS] + ["kaomoji", "kitchen"]
    for n in range(4):
        state = make_state() if n else state_of({}, {})
        OUT.append({"case": "a state", "n": n, "state": state})
        kitchen = kitchen_table()
        kitchen_items = {k: v.decode() for k, v in kitchen.items()}
        for tab in tabs:
            for q in R.sample(QUERIES, 4) + [""]:
                bases = [None]
                if tab == "kitchen":
                    bases += [BY_NORM[k] for k in R.sample(sorted(kitchen), 3)]
                for base in bases:
                    p = panel(state, tab, q, kitchen if tab == "kitchen" else None, base)
                    secs = grid.Grid.sections(p)
                    OUT.append({"case": "sections", "state": n, "tab": tab, "query": q,
                                "kitchen": kitchen_items if tab == "kitchen" else None,
                                "base": base.base if base else None,
                                "out": [{"title": t, "kind": k, "items": [item(x) for x in items]} for t, items, k in secs]})
        OUT.append({"case": "sections", "state": n, "tab": "kitchen", "query": "", "kitchen": None, "base": None,
                    "out": [{"title": t, "kind": k, "items": [item(x) for x in items]}
                            for t, items, k in grid.Grid.sections(panel(state, "kitchen", ""))]})
        for word in R.sample(QUERIES, 25) + ["joy", "fire", "thumbs_up", "red_heart", "", "_"]:
            data._state = state
            compose._emoji_list = EMOJI
            OUT.append({"case": "suggest", "state": n, "word": word,
                        "out": [list(x) for x in compose.emoji_matching(word)]})
    path = HERE / "emoji.jsonl"
    with open(path, "w") as f:
        for c in OUT:
            f.write(json.dumps(c, ensure_ascii=False) + "\n")
    print(f"{len(OUT)} cases -> {path}")


if __name__ == "__main__":
    main()
