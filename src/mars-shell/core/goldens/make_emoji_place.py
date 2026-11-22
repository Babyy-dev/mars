#!/usr/bin/env python3

import json
import random
import sys
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")
REPO = HERE.parents[3]

from mars_shell.panels.emoji import data, kitchen, place

data.DATA = REPO / "mars/.local/share/mars/data/emoji.tsv"
data.KAOMOJI_DATA = REPO / "mars/.local/share/mars/data/kaomoji.tsv"
R = random.Random(20261115)
OUT = []

SIZES = [(382, 421), (384, 431), (200, 100), (1000, 900), (3000, 2000)]
SCALES = [1, 1.25, 1.5, 1.6, 2]
RESOLUTIONS = [(2880, 1800), (1920, 1080), (2560, 1440), (3840, 2160), (1366, 768)]


def whole_pixel_scales(w, h):
    return [s for s in SCALES if (w / s).is_integer() and (h / s).is_integer()]


def monitor(name, x, y, focused):
    w, h = R.choice(RESOLUTIONS)
    m = {"id": R.randint(0, 9), "name": name, "x": x, "y": y, "width": w, "height": h,
         "scale": R.choice(whole_pixel_scales(w, h)), "focused": focused}
    t = R.choice([0, 0, 0, 1, 2, 3, None])
    if t is not None:
        m["transform"] = t
    return m


def size(m):
    w, h = m["width"] / m["scale"], m["height"] / m["scale"]
    return (h, w) if m.get("transform", 0) % 2 else (w, h)


def monitors():
    n = R.choice([0, 1, 1, 1, 2, 2, 3])
    out, x = [], R.choice([0, 0, -1920, 500])
    focus = R.randrange(n) if n and R.random() < 0.9 else -1
    for i in range(n):
        m = monitor(["eDP-1", "DP-1", "HDMI-A-1"][i], x, R.choice([0, 0, 0, -300, 200]), i == focus)
        out.append(m)
        x += int(size(m)[0])
    return out


def point(mons):
    if not mons or R.random() < 0.1:
        return R.randint(-3000, 9000), R.randint(-2000, 5000)
    m = R.choice(mons)
    w, h = size(m)
    edge = R.random()
    if edge < 0.25:
        return m["x"] + R.choice([0, 1, 5, int(w) - 1, int(w) - 5]), m["y"] + R.randint(0, int(h) - 1)
    if edge < 0.5:
        return m["x"] + R.randint(0, int(w) - 1), m["y"] + R.choice([0, 3, int(h) - 1, int(h) - 30])
    return m["x"] + R.randint(0, int(w) - 1), m["y"] + R.randint(0, int(h) - 1)


def window(mons):
    if R.random() < 0.15:
        return {}
    x, y = point(mons)
    return {"address": "0x1", "at": [x - R.randint(0, 800), y - R.randint(0, 500)],
            "size": [R.randint(50, 2400), R.randint(40, 1500)], "class": "x"}


def caret(mons):
    r = R.random()
    if r < 0.2:
        return None
    if r < 0.35:
        return {"active": False}
    if r < 0.45:
        return {"active": True, "why": "no caret sent", "v3": True}
    x, y = point(mons)
    return {"active": True, "x": x, "y": y, "w": R.choice([1, 2]), "h": R.choice([0, 1, 18, 20, 40])}


def cursor(mons, win):
    r = R.random()
    if r < 0.1:
        return None
    if win and r < 0.5:
        (wx, wy), (ww, wh) = win["at"], win["size"]
        return {"x": wx + R.randrange(ww), "y": wy + R.randrange(wh)}
    x, y = point(mons)
    return {"x": x, "y": y}


def placement_case():
    mons = monitors()
    win = window(mons)
    answers = {"monitors": mons, "marscaret": caret(mons), "activewindow": win, "cursorpos": cursor(mons, win)}
    if R.random() < 0.03:
        answers["monitors"] = None
    if R.random() < 0.03:
        answers["activewindow"] = None
    asked = []

    def hypr(command, fallback=True):
        asked.append(command)
        return answers[command]

    place.hypr = hypr
    w, h = R.choice(SIZES)
    typed = R.random() < 0.8
    out = place.placement(w, h, typed)
    OUT.append({"case": "place", "width": w, "height": h, "typed": typed, "answers": answers, "asked": asked,
                "out": [out[0], out[1], out[2], list(out[3])]})


def main():
    for _ in range(3000):
        placement_case()

    emoji = data.load_emoji()
    keys = {data.norm(e.base) for e in R.sample(emoji, 600)} | {"🦄🦄", "x"}
    for table in (None, {k: b"" for k in sorted(keys)}):
        me = SimpleNamespace(kitchen=table)
        OUT.append({"case": "has", "keys": None if table is None else sorted(keys),
                    "out": [kitchen.Kitchen.kitchen_has(me, e) for e in emoji]})

    for path in ["u1f431/u1f431_u1f600", "20201001/u1f431/u1f431_u1f600", "a", "x/y/z", "u2764-ufe0f/u2764-ufe0f_u1f525",
                 "..", "a.b/c.d"]:
        OUT.append({"case": "sticker", "path": path, "out": kitchen.Kitchen.sticker_file(path).name,
                    "url": data.KITCHEN_IMG.format(path)})

    path = HERE / "emoji_place.jsonl"
    with open(path, "w") as f:
        for c in OUT:
            f.write(json.dumps(c, ensure_ascii=False) + "\n")
    print(f"{len(OUT)} cases -> {path}")


if __name__ == "__main__":
    main()
