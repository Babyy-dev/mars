#!/usr/bin/env python3
"""Goldens for what today's Now Playing panel computes beside the players (INTERFACE.md 7.1).

    python3 -I goldens/make_media_panel.py      (from core/; writes goldens/media_panel.jsonl)

  - accent: art.py's accent_of(img, dark) for both themes, on images made here by formula
    (bands, gradients, noise, palettes, grey, 16-bit grey, alpha, tiny, tall; PNG and JPEG),
    opened and converted as art.make_art does. Never a real cover. Each case carries the
    encoded image (hex) and the 8-colour palette PIL's quantize gave, with its counts.
  - wave: wave.py's Cava.read over made-up cava output lines: the band levels it keeps.
  - hidden: players.Players.hidden() on a stand-in Players (made-up endpoints, streams and a
    process tree), endpoint_pid, identity and descends replaced by the case's own.
"""

import io
import json
import random
import sys
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from PIL import Image

from mars_shell.panels.media import art, players, wave

R = random.Random(20261116)
OUT = []


def emit(case):
    OUT.append(json.dumps(case, ensure_ascii=False))


def opened_as_make_art(data: bytes) -> Image.Image:
    with Image.open(io.BytesIO(data)) as src:
        if src.mode.startswith("I"):
            src = src.convert("I").point(lambda v: v / 256)
        return src.convert("RGB")


def palette_of(img: Image.Image):
    small = img.convert("RGB").resize((48, 48))
    quant = small.quantize(colors=8, method=Image.Quantize.MEDIANCUT)
    palette = quant.getpalette()
    return [[count, palette[idx * 3: idx * 3 + 3]] for count, idx in quant.getcolors()]


def encoded(img: Image.Image, fmt: str, **options) -> bytes:
    out = io.BytesIO()
    img.save(out, fmt, **options)
    return out.getvalue()


def accent_case(name: str, data: bytes):
    img = opened_as_make_art(data)
    emit({"case": "accent", "name": name, "image": data.hex(), "size": list(img.size),
          "palette": palette_of(img), "dark": art.accent_of(img, True), "light": art.accent_of(img, False)})


def bands(width, height, colours):
    img = Image.new("RGB", (width, height))
    y = 0
    for colour, share in colours:
        rows = round(height * share)
        img.paste(colour, (0, y, width, min(height, y + rows)))
        y += rows
    return img


def gradient(width, height):
    img = Image.new("RGB", (width, height))
    px = img.load()
    for x in range(width):
        for y in range(height):
            px[x, y] = ((x * 255) // max(1, width - 1), (y * 200) // max(1, height - 1), 255 - (x * y) % 256)
    return img


def noise(width, height, spread, base):
    img = Image.new("RGB", (width, height))
    px = img.load()
    for x in range(width):
        for y in range(height):
            px[x, y] = tuple(max(0, min(255, c + R.randint(-spread, spread))) for c in base)
    return img


def blocks(width, height, count):
    img = Image.new("RGB", (width, height), tuple(R.randrange(256) for _ in range(3)))
    for _ in range(count):
        x0, y0 = R.randrange(width), R.randrange(height)
        x1, y1 = R.randrange(x0, width + 1), R.randrange(y0, height + 1)
        img.paste(tuple(R.randrange(256) for _ in range(3)), (x0, y0, x1, y1))
    return img


def accent_cases():
    accent_case("bands", encoded(bands(120, 120, [((220, 30, 40), 0.4), ((20, 160, 150), 0.3),
                                                   ((240, 220, 30), 0.2), ((110, 40, 160), 0.1)]), "PNG"))
    accent_case("gradient", encoded(gradient(200, 120), "PNG"))
    accent_case("grey noise", encoded(noise(64, 64, 40, (128, 128, 128)).convert("L"), "PNG"))
    dark = Image.new("RGB", (100, 100), (8, 6, 10))
    dark.paste((250, 140, 20), (40, 40, 60, 60))
    accent_case("dark with a spot", encoded(dark, "PNG"))
    accent_case("pale", encoded(noise(80, 80, 6, (236, 240, 250)), "PNG"))
    accent_case("noise jpeg", encoded(noise(320, 180, 60, (90, 140, 200)), "JPEG", quality=90))
    accent_case("blocks jpeg", encoded(blocks(300, 300, 9), "JPEG", quality=85))
    accent_case("gradient jpeg 4:4:4", encoded(gradient(160, 160), "JPEG", quality=95, subsampling=0))
    accent_case("palette", encoded(bands(90, 60, [((200, 20, 120), 0.5), ((30, 200, 90), 0.5)]).convert(
        "P", palette=Image.Palette.ADAPTIVE, colors=6), "PNG"))
    rgba = gradient(70, 70).convert("RGBA")
    rgba.putalpha(Image.linear_gradient("L").resize((70, 70)))
    accent_case("rgba", encoded(rgba, "PNG"))
    grey16 = Image.linear_gradient("L").resize((64, 64)).convert("I")
    grey16 = grey16.point(lambda v: v * 257).convert("I;16")
    accent_case("grey 16-bit", encoded(grey16, "PNG"))
    accent_case("tiny", encoded(blocks(10, 7, 3), "PNG"))
    accent_case("exactly 48", encoded(blocks(48, 48, 5), "PNG"))
    accent_case("tall", encoded(bands(60, 300, [((10, 90, 220), 0.7), ((230, 120, 10), 0.3)]), "PNG"))
    accent_case("wide", encoded(bands(400, 50, [((140, 220, 40), 0.5), ((40, 40, 40), 0.5)]), "PNG"))
    la = Image.merge("LA", (Image.linear_gradient("L").resize((40, 40)), Image.new("L", (40, 40), 128)))
    accent_case("grey with alpha", encoded(la, "PNG"))
    accent_case("one bit", encoded(blocks(40, 40, 4).convert("1"), "PNG"))
    accent_case("solid red", encoded(Image.new("RGB", (32, 32), (200, 40, 40)), "PNG"))
    for n in range(14):
        width, height = R.randrange(20, 160), R.randrange(20, 160)
        accent_case(f"blocks {n}", encoded(blocks(width, height, R.randrange(2, 14)), "PNG"))


class Lines:
    def __init__(self, lines):
        self.stdout = [line.encode() for line in lines]

    def wait(self):
        return 0


def wave_cases():
    samples = ["0;0;0;0;0;", "500;250;0;1000;1200;", "1;2;3;4;5", "999;998;997;996;995;\n", "12;34;56;",
               "7;8;9;10;11;12;", "x1y2z3w4v5", "100;200;300;400;500;600", "", "65;5;800;1000;20000000000000;"]
    for line in samples:
        cava = wave.Cava()
        proc = Lines([line])
        cava.proc = proc
        cava.read(proc)
        emit({"case": "wave", "line": line, "levels": cava.targets})


def endpoint(instance, pid, status, title, app):
    return SimpleNamespace(props=SimpleNamespace(player_instance=instance, playback_status=status),
                           pid=pid, title=title, app=app)


def hidden_case(endpoints, streams, parents):
    stand_in = SimpleNamespace(streams=SimpleNamespace(items=streams), all=lambda: endpoints,
                               showable=lambda p: p.props.playback_status in (players.PLAYING, players.PAUSED)
                               and bool(p.title),
                               track=lambda p: {"title": p.title})
    players.endpoint_pid = lambda p: p.pid
    players.identity = lambda p: p.app

    def descends(pid, ancestor):
        for _ in range(16):
            if pid == ancestor:
                return True
            if pid <= 1 or pid not in parents:
                return False
            pid = parents[pid]
        return False

    players.descends = descends
    out = players.Players.hidden(stand_in)
    emit({"case": "hidden",
          "endpoints": [{"instance": e.props.player_instance, "pid": e.pid, "status": e.props.playback_status.value_nick,
                         "title": e.title, "app": e.app} for e in endpoints],
          "streams": streams, "parents": {str(k): v for k, v in parents.items()}, "out": out})


STATUSES = [players.PLAYING, players.PAUSED, players.Playerctl.PlaybackStatus.STOPPED]
PAGES = ["Despacito", "Kesariya - Lyrical", "Lo-fi beats", "News", "Song A", ""]


def stream_name(title):
    return R.choice([f"{title} - YouTube", f"({R.randrange(1, 20)}) {title} - YouTube", title, f"{title} — Zen",
                     "YouTube", f"{title} - Site"])


def random_hidden_case():
    pids = [100, 200, 300]
    parents = {101: 100, 102: 101, 201: 200, 301: 1, 103: 102}
    endpoints = []
    for n, instance in enumerate(R.sample(["firefox.instance_1_2", "chromium.instance9", "spotify", "zen.instance_7",
                                           "ferdium.instance3"], R.randrange(0, 4))):
        endpoints.append(endpoint(instance, R.choice(pids + [0]), R.choice(STATUSES), R.choice(PAGES),
                                  instance.split(".")[0].capitalize()))
    streams = []
    for serial in R.sample(range(10, 60), R.randrange(0, 6)):
        title = R.choice(PAGES + [e.title for e in endpoints])
        streams.append({"serial": serial, "pid": R.choice([100, 101, 102, 103, 200, 201, 301, 999]),
                        "name": stream_name(title)})
    hidden_case(endpoints, streams, parents)


def hidden_cases():
    browser = endpoint("firefox.instance_1_2", 100, players.PLAYING, "Despacito", "Firefox")
    hidden_case([browser], [{"serial": 5, "pid": 100, "name": "Despacito - YouTube"},
                            {"serial": 9, "pid": 102, "name": "(3) Lo-fi beats - YouTube"}], {101: 100, 102: 101})
    hidden_case([browser], [{"serial": 5, "pid": 100, "name": "Something else"},
                            {"serial": 9, "pid": 100, "name": "Another"}], {})
    paused = endpoint("chromium.instance9", 200, players.PAUSED, "Song A", "Chromium")
    hidden_case([paused], [{"serial": 3, "pid": 201, "name": "Other tab - Site"}], {201: 200})
    hidden_case([], [{"serial": 3, "pid": 201, "name": "Other tab"}], {})
    for _ in range(60):
        random_hidden_case()


def main():
    accent_cases()
    wave_cases()
    hidden_cases()
    (HERE / "media_panel.jsonl").write_text("\n".join(OUT) + "\n", encoding="utf-8")
    print(f"{len(OUT)} cases -> {HERE / 'media_panel.jsonl'}")


if __name__ == "__main__":
    main()
