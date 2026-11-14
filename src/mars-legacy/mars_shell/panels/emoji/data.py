"""The emoji, kaomoji and Emoji Kitchen data, search, and what's remembered (frecency,
skin tones). No GTK: __main__.py's data builders use it too.
"""

import json
import os
import subprocess
import time
import urllib.request
from dataclasses import dataclass
from pathlib import Path


DATA = Path.home() / ".local/share/mars/data/emoji.tsv"  # (stowed from mars/.local/share/mars/data)
KAOMOJI_DATA = DATA.with_name("kaomoji.tsv")
STATE = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state")) / "mars/emoji.json"
EMOJI_FONT = "/usr/share/fonts/noto/NotoColorEmoji.ttf"
TONE_MODIFIERS = "🏻🏼🏽🏾🏿"
# (group in the data, tab icon, section title)
GROUPS = [
    ("smileys-emotion", "😀", "Smileys & Emotion"),
    ("people-body", "👋", "People & Body"),
    ("animals-nature", "🐻", "Animals & Nature"),
    ("food-drink", "🍔", "Food & Drink"),
    ("travel-places", "✈️", "Travel & Places"),
    ("activities", "⚽", "Activities"),
    ("objects", "💡", "Objects"),
    ("symbols", "🔣", "Symbols"),
    ("flags", "🏁", "Flags"),
]
FREQUENT = ("frequent", "󰄉", "Frequently Used")
ALL = ("all", "󰕰", "All")
KAOMOJI = ("kaomoji", "ツ", "Kaomoji")
KITCHEN = ("kitchen", "🧪", "Emoji Kitchen: mix two emoji into a sticker")
FREQUENT_MAX = 27          # 3 rows
HALF_LIFE = 3 * 86400      # a use counts half as much after 3 days (frecency)
USES_KEPT = 20             # timestamps remembered per emoji


# ── data build (run once, by hand) ──────────────────────────────────────
def font_codepoints(path: str) -> set[int]:
    out = subprocess.run(["fc-query", "--format", "%{charset}", path],
                         capture_output=True, text=True, check=True).stdout
    cps = set()
    for part in out.split():
        lo, _, hi = part.partition("-")
        cps.update(range(int(lo, 16), int(hi or lo, 16) + 1))
    return cps


def build_data(csv_path: str):
    import csv

    have = font_codepoints(EMOJI_FONT)
    joiners = {0x200D, 0xFE0F, 0xFE0E, 0x20E3} | set(range(0xE0020, 0xE0080))  # ZWJ, VS, keycap, tag chars
    groups = {g for g, _, _ in GROUPS}

    def drawable(s: str) -> bool:
        return all(ord(c) in have or ord(c) in joiners for c in s)

    rows = sorted(csv.DictReader(open(csv_path, encoding="utf-8")), key=lambda r: int(r["order"] or 1e9))
    tones: dict[str, list[str]] = {}
    for r in rows:  # one uniform tone per variant; skip mixed ones like "1,3"
        if r["skintone"] in "12345" and r["skintone"] and r["skintone_base_hexcode"]:
            tones.setdefault(r["skintone_base_hexcode"], [""] * 5)[int(r["skintone"]) - 1] = r["emoji"]

    lines, dropped = [], 0
    for r in rows:
        if r["group"] not in groups or r["skintone"] or not r["emoji"]:
            continue
        if not drawable(r["emoji"]):
            dropped += 1
            continue
        t = tones.get(r["hexcode"], [])
        t = " ".join(t) if len(t) == 5 and all(t) and all(map(drawable, t)) else ""
        tags = ", ".join(dict.fromkeys(x.strip() for x in (r["tags"] + "," + r["openmoji_tags"]).split(",") if x.strip()))
        fields = [r["emoji"], r["group"], r["subgroups"], r["annotation"], tags, t]
        lines.append("\t".join(f.replace("\t", " ") for f in fields))
    DATA.parent.mkdir(parents=True, exist_ok=True)
    DATA.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{DATA}: {len(lines)} emoji ({dropped} not in {EMOJI_FONT} skipped)")


KITCHEN_SRC = "https://raw.githubusercontent.com/xsalazar/emoji-kitchen-backend/main/app/metadata.json"
# one line per emoji: "emoji TAB partner=path partner=path ..." (emoji without U+FE0F)
KITCHEN_LIST = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "mars/emoji-kitchen-v2.tsv"
KITCHEN_IMG = "https://www.gstatic.com/android/keyboard/emojikitchen/{}.png"
KITCHEN_CACHE = KITCHEN_LIST.parent / "emoji-kitchen"  # downloaded stickers


def update_kitchen():
    """Emoji Kitchen (Gboard's emoji mashups): fetch the list of pairs that exist from the
    community-kept metadata behind emojikitchen.dev (~100MB JSON; Google publishes no index)
    and keep, per emoji, its partners and their image paths (~6MB). Runs in its own process
    (`--update-kitchen`): the daemon never holds the JSON, and reads one line per emoji
    (~620) instead of parsing 147k pairs, which would leave ~50MB of freed-but-kept
    Python heap behind.
    The images themselves come from Google's gstatic CDN, no API key, cached as they're seen."""
    import tempfile
    import urllib.request

    KITCHEN_LIST.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryFile() as raw:
        with urllib.request.urlopen(KITCHEN_SRC, timeout=60) as r:
            while chunk := r.read(1 << 20):
                raw.write(chunk)
        raw.seek(0)
        meta = json.load(raw)
    pairs = {}
    for entry in meta["data"].values():
        for combos in entry["combinations"].values():
            for c in combos:
                if not c.get("isLatest", True):
                    continue
                path = c["gStaticUrl"].split("/emojikitchen/", 1)[1].removesuffix(".png")
                a, b = (c["leftEmoji"].replace("\ufe0f", ""), c["rightEmoji"].replace("\ufe0f", ""))
                pairs[(a, b) if a <= b else (b, a)] = path
    partners: dict[str, list[str]] = {}
    for (a, b), path in pairs.items():
        partners.setdefault(a, []).append(f"{b}={path}")
        if a != b:
            partners.setdefault(b, []).append(f"{a}={path}")
    tmp = KITCHEN_LIST.with_suffix(".tmp")
    tmp.write_text("".join(f"{e}\t{' '.join(v)}\n" for e, v in partners.items()), encoding="utf-8")
    tmp.replace(KITCHEN_LIST)
    print(f"{KITCHEN_LIST}: {len(pairs)} mashups of {len(partners)} emoji")


@dataclass
class Emoji:
    base: str
    group: str
    name: str
    name_words: list[str]
    tag_words: list[str]
    hay: str
    tones: list[str]     # the 5 skin-tone variants, light to dark, or []
    order: int

    def glyph(self, tone: int) -> str:
        return self.tones[tone - 1] if tone and self.tones else self.base


@dataclass
class Kao:
    text: str
    section: str
    name: str      # its search words, shown as its name
    hay: str


@dataclass
class Mix:
    """An Emoji Kitchen sticker: `path` is its gstatic image, minus host and .png."""
    base: Emoji
    partner: Emoji
    path: str

    @property
    def name(self) -> str:
        return f"{self.base.name} + {self.partner.name}"


def norm(s: str) -> str:
    """Emoji Kitchen's list drops the U+FE0F emoji-style selectors our data has."""
    return s.replace("\ufe0f", "")


def load_kaomoji() -> list[Kao]:
    out = []
    for line in KAOMOJI_DATA.read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            text, section, tags = line.split("\t")
            out.append(Kao(text, section, tags, f"{section} {tags}".lower()))
    return out


def words(text: str) -> list[str]:
    return [w for w in text.lower().replace(":", " ").replace(",", " ").replace("-", " ").split() if w]


def load_emoji() -> list[Emoji]:
    out = []
    for i, line in enumerate(DATA.read_text(encoding="utf-8").splitlines()):
        glyph, group, sub, name, tags, tones = line.split("\t")
        nw, tw = words(name), words(tags) + words(sub)
        out.append(Emoji(glyph, group, name, nw, tw, " ".join(nw + tw), tones.split(), i))
    return out


def score(e: Emoji, terms: list[str]) -> int | None:
    """Lower is better; None means not every term matched."""
    total = 0
    for t in terms:
        if t in e.name_words:
            total += 0
        elif t in e.tag_words:
            total += 1
        elif any(w.startswith(t) for w in e.name_words):
            total += 2
        elif any(w.startswith(t) for w in e.tag_words):
            total += 3
        elif t in e.hay:
            total += 6
        else:
            return None
    return total + len(e.name_words)  # shorter names first: "cat" beats "cat with wry smile"


# ── state: usage (frecency) and per-emoji skin tone ─────────────────────
def load_state() -> dict:
    """{"uses": {base: [unix time, ...]}, "tones": {base: 1-5}}"""
    try:
        s = json.loads(STATE.read_text())
    except (OSError, ValueError):
        s = {}
    uses = {k: [float(t) for t in v][-USES_KEPT:] for k, v in dict(s.get("uses", {})).items() if isinstance(v, list)}
    now = time.time()
    for i, base in enumerate(s.get("recent", [])):  # older format: a recency list
        uses.setdefault(base, [now - 60 * (i + 1)])
    tones = {k: int(v) for k, v in dict(s.get("tones", {})).items() if 1 <= int(v) <= 5}
    return {"uses": uses, "tones": tones}


_state = None


def shared_state() -> dict:
    """The one state for this process (the emoji panel, and the Inbox's ":word" emoji, count
    into the same, so neither saves over the other's uses), read the first time it's asked for."""
    global _state
    if _state is None:
        _state = load_state()
    return _state


def count_use(state: dict, base: str, now: float | None = None) -> None:
    """One more use of `base` (the most used come first: frecency)."""
    state["uses"][base] = (state["uses"].get(base, []) + [now if now is not None else time.time()])[-USES_KEPT:]


def save_state(state: dict):
    try:
        STATE.parent.mkdir(parents=True, exist_ok=True)
        tmp = STATE.with_suffix(".tmp")
        tmp.write_text(json.dumps(state, ensure_ascii=False))
        tmp.replace(STATE)
    except OSError:
        pass


def frecency(stamps: list[float], now: float) -> float:
    return sum(0.5 ** ((now - t) / HALF_LIFE) for t in stamps)
