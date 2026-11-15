#!/usr/bin/env python3
"""Goldens for media.now's bar fields, from today's bar (INTERFACE.md 7.1).

    python3 -I goldens/make_media_bar.py      (from core/; writes goldens/media_bar.jsonl)

The real BarPanel.on_players (panels/bar/panel.py) runs on a stand-in `self` whose Players
gives a made-up player (status, the track as Players.track() has it, its identity), and
the bars record nothing: what's kept is `self.media`, the (label, playing, tooltip) every
bar's title shows, or None when the title is hidden. Every title, artist and album here is
made up.
"""

import json
import random
import sys
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from mars_shell.panels.bar import panel

R = random.Random(20261115)
TITLES = ["", "Song One", "A Long Title (Official Video)", "Track 7", "Ünïcödé · Title", "ガラス", "x" * 90,
          "Artist Name - Song Title", "Song [Lyrics]"]
ARTISTS = ["", "Alpha Beta", "Someone, Another", "Band · Name", "Channel - Topic"]
ALBUMS = ["", "First Album", "Live at Somewhere", "Song One"]
IDS = ["Spotify", "Zen", "Mpv", "Firefox", ""]
STATUSES = ["Playing", "Paused", "Stopped", None]


def run(c):
    status = {"Playing": panel.PLAYING, "Paused": panel.PAUSED, "Stopped": panel.PAUSED.__class__.STOPPED}.get(c["status"])
    player = SimpleNamespace(props=SimpleNamespace(playback_status=status), ident=c["identity"]) if c["player"] else None
    panel.identity = lambda p: p.ident
    fake = SimpleNamespace(lock=None, bars={}, media="unset",
                           players=SimpleNamespace(current=lambda: player, track=lambda p: c["info"]))
    fake.show_media = lambda bar: None
    panel.BarPanel.on_players(fake)
    return None if fake.media is None else list(fake.media)


def main():
    cases = []
    for _ in range(600):
        info = {"title": R.choice(TITLES), "artist": R.choice(ARTISTS), "album": R.choice(ALBUMS),
                "length": R.choice([0.0, 215.3]), "art": "", "url": R.choice(["", "https://www.youtube.com/watch?v=abcdefghijk",
                                                                               "file:///music/a%20song.mp3"])}
        cases.append({"player": R.random() < 0.95, "status": R.choice(STATUSES), "identity": R.choice(IDS), "info": info})
    target = HERE / "media_bar.jsonl"
    with open(target, "w") as f:
        for c in cases:
            c["out"] = run(c)
            f.write(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n")
    print(f"{len(cases)} cases -> {target}", file=sys.stderr)


if __name__ == "__main__":
    main()
