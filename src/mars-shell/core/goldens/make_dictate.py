#!/usr/bin/env python3
"""Goldens for the dictate module's pill, from today's Python (INTERFACE.md 7.1).

    python3 -I goldens/make_dictate.py      (from core/; writes goldens/dictate.jsonl)

panels/dictate/panel.py's DictatePanel runs on a stand-in `self`: its springs are plain
targets, the pill's measuring is stubbed, the Panel base's show/hide/once are recorded
(a hide runs on_hide at once: see pill.rs on why that answers the same), time.monotonic()
is frozen and moved by the events, and store.py's word list lives in a temp dir. Random
runs of mars-dictate's datagrams, the pointer, the Undo chip and time passing; after each
event the pill's mode, words, message, Undo offer, armed, the level it drew, how many fresh
starts and messages there were, and words.tsv.
"""

import json
import random
import sys
import tempfile
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
SHELL = HERE.parents[2] / "mars-legacy"
TMP = Path(tempfile.mkdtemp())
sys.path.insert(0, str(SHELL))
warnings.simplefilter("ignore")

from mars_shell.panels.dictate import panel as dp
from mars_shell.panels.dictate import store

store.DATA = TMP
store.WORDS = TMP / "words.tsv"
NOW = [1000.0]
dp.time = SimpleNamespace(monotonic=lambda: NOW[0])
dp.print = lambda *a, **k: None


class Spring:
    def __init__(self, v=0.0):
        self.target = v
        self.value = v
        self.speed = 0.0

    def jump(self, v):
        self.target = self.value = v
        self.speed = 0.0

    def set_feel(self, feel):
        pass


class PillStub:
    def set_words(self, text):
        return 7.0 * len(text)

    def message_width(self, message):
        return 200.0

    def chip(self, *a):
        return None

    def get_width(self):
        return 300

    def get_height(self):
        return 44

    def set_cursor_from_name(self, name):
        pass


def stand_in():
    s = SimpleNamespace(mode=None, message=None, colors=None, words="", levels=[], opening=dp.RAMP, slots={},
                        scroll=0.0, action=None, pointed=False, expired=False, shown=False, caption_w=80.0,
                        pill=PillStub(), timers=[], resets=0, says=0, shook=False, heard=None)
    for name in ("width", "voice", "aura", "armed", "work", "stop", "caption", "text", "check", "glow", "shake",
                 "hover", "text_w", "text_x"):
        setattr(s, name, Spring())
    s.bars = Spring(1.0)
    for name in ("on_command", "set_words", "set_state", "wanted_width", "drop_caption", "finish",
                 "learned", "message_over", "on_pointer", "on_chip", "on_hide"):
        setattr(s, name, getattr(dp.DictatePanel, name).__get__(s))
    real_reset = dp.DictatePanel.reset.__get__(s)
    real_say = dp.DictatePanel.say.__get__(s)

    def reset():
        s.resets += 1
        real_reset()

    def say(*a, **k):
        s.says += 1
        s.shook = s.shook or bool(k.get("shake"))
        real_say(*a, **k)

    real_loudness = dp.DictatePanel.loudness.__get__(s)

    def loudness(rms):
        s.heard = real_loudness(rms)
        return s.heard

    s.reset, s.say, s.loudness = reset, say, loudness
    s.ensure_built = s.recolor = s.animate = s.place = lambda: None
    s.clickable = lambda on: None
    s.ticker = SimpleNamespace(stop=lambda: None, run=lambda: None)

    def show():
        s.shown = True

    def hide():
        if not s.shown:
            return
        s.shown = False
        s.timers.clear()
        s.on_hide()

    def appear():
        if not s.shown:
            show()

    def once(ms, fn):
        s.timers.append((NOW[0] + ms / 1000, fn))

    s.show, s.hide, s.appear, s.once = show, hide, appear, once
    return s


def click_undo(s):
    """The chip's click (on_click with the pointer on the chip)."""
    if s.mode == "message" and s.action:
        action, s.action = s.action, None
        action()


def advance(s, dt):
    end = NOW[0] + dt
    while True:
        due = sorted((t for t in s.timers if t[0] <= end), key=lambda t: t[0])
        if not due:
            break
        t, fn = due[0]
        s.timers.remove((t, fn))
        NOW[0] = max(NOW[0], t)
        fn()
    NOW[0] = end


def view(s, level):
    m = s.message
    message = None
    if m:
        message = {"icon": m[0], "text": m[1], "role": m[2], "chip": m[3] if len(m) > 3 else None}
    return {"mode": s.mode, "live": s.words, "message": message,
            "undo": bool(s.action) and s.mode == "message", "armed": s.armed.target == 1.0,
            "level": level, "count": s.resets + s.says, "shook": s.shook}


R = random.Random(20261114)
WORDS = ["hello", "hello world", "hello world this", "Judy", "", "  spaced  "]
STATES = ["listening", "loading", "hands-free", "working", "muted", "failed", "nothing-yet", "done", "bogus"]


def room_rms():
    return repr(10 ** R.uniform(-4.5, -3.0))


def voice_rms():
    return repr(10 ** R.uniform(-3, -0.5))


def rms_value():
    r = R.random()
    if r < 0.1:
        return R.choice(["0", "0.0", "-1", "abc", "1e-12", "inf", "1_0e-3"])
    if r < 0.4:
        return room_rms()
    return voice_rms()


def events(n, s):
    for _ in range(n):
        if s.mode in dp.LISTENING and R.random() < 0.6:
            for _ in range(R.randrange(1, 12)):
                yield ["send", "level", rms_value()]
                yield ["wait", 0.032]
            continue
        k = R.random()
        if k < 0.18:
            yield ["send", "state", R.choice(STATES)]
        elif k < 0.50:
            yield ["send", "level", rms_value()]
        elif k < 0.60:
            yield ["send", "live", *([R.choice(WORDS)] if R.random() < 0.95 else [])]
        elif k < 0.66:
            yield ["send", "learned", R.choice(["judy", "Judie"]), R.choice(["Judy", "Judie"])]
        elif k < 0.71:
            yield ["send", "done"]
        elif k < 0.74:
            yield ["send", "hide"]
        elif k < 0.76:
            yield ["send", R.choice(["state", "level", "learned", "bogus"])]
        elif k < 0.80:
            yield ["pointer", R.random() < 0.5]
        elif k < 0.84:
            yield ["undo"]
        else:
            yield ["wait", R.choice([0.032, 0.032, 0.032, 0.1, 0.5, 0.65, 1.5, 2.0, 4.5, 5.2])]


SCRIPTED = [
    [["send", "state", "listening"], ["send", "done"], ["wait", 0.55], ["wait", 0.1]],
    [["send", "state", "muted"], ["wait", 1.0], ["send", "state", "muted"], ["wait", 1.0], ["wait", 1.0]],
    [["send", "learned", "judy", "Judy"], ["pointer", True], ["wait", 5.1], ["pointer", False], ["wait", 0.1]],
    [["send", "learned", "judy", "Judy"], ["undo"], ["wait", 1.85], ["wait", 0.1]],
]


def main():
    n = 0
    with open(HERE / "dictate.jsonl", "w", encoding="utf-8") as f:
        for run in range(-len(SCRIPTED), 30):
            NOW[0] = 10_000.0 + run * 100
            words_tsv = "# my words\njudy\tJudy\nJUDIE\tJudie\nbob\tBob\n" if run % 3 else "judie\tJudie\n"
            store.WORDS.write_text(words_tsv)
            s = stand_in()
            f.write(json.dumps({"run": run, "now": NOW[0], "words_tsv": words_tsv}) + "\n")
            last_tsv = words_tsv
            for ev in (SCRIPTED[run] if run < 0 else events(R.randrange(15, 45), s)):
                s.heard, s.shook = None, False
                if ev[0] == "send":
                    s.on_command(ev[1:])
                elif ev[0] == "pointer":
                    s.on_pointer(*((10, 10) if ev[1] else (None, None)))
                elif ev[0] == "undo":
                    click_undo(s)
                elif ev[0] == "wait":
                    advance(s, ev[1])
                case = {"event": ev, "now": NOW[0], **view(s, s.heard)}
                tsv = store.WORDS.read_text()
                if tsv != last_tsv:
                    case["words_tsv"] = last_tsv = tsv
                f.write(json.dumps(case, ensure_ascii=False) + "\n")
                n += 1
    print(f"{n} events -> {HERE / 'dictate.jsonl'}")


if __name__ == "__main__":
    main()
