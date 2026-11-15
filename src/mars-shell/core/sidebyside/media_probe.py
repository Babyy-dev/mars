#!/usr/bin/env python3
"""Reference probe for media (INTERFACE.md 7.3): what today's Python shows, read-only.

    python3 -I sidebyside/media_probe.py SCRATCH [EVERY_S]

players.Players (Playerctl, the live session bus; it only reads the players), with its
runtime files (the choice, the per-track memory, the clock) pointed at copies in SCRATCH,
so current() choosing a player writes nothing of the live shell's; the lyrics from a copy
of ~/.cache/mars-media with the network cut off (a lookup not cached comes back "offline"
and isn't cached). Every EVERY_S seconds (default 5) one JSON line in compare_media.py's
terms: the player shown, its names, status, length, position, abilities, identity; the
tabs; the lyrics' kind and first line times as the panel would place them.
"""

import hashlib
import json
import os
import shutil
import sys
import time
from types import SimpleNamespace
import urllib.error
import warnings
from pathlib import Path

SHELL = Path(__file__).resolve().parents[3] / "mars-legacy"
sys.path.insert(0, str(SHELL))
warnings.simplefilter("ignore")

from gi.repository import GLib

from mars_shell.panels.media import bar, common, lyrics, players, sponsorblock
from mars_shell.panels.bar import panel as bar_panel

scratch = Path(sys.argv[1])
every = float(sys.argv[2]) if len(sys.argv) > 2 else 5.0
for name in ("CHOICE", "KNOWN", "CLOCK", "OFFSET"):
    live = getattr(common, name)
    copy = scratch / live.name
    if live.exists():
        shutil.copy(live, copy)
    setattr(common, name, copy)
    if hasattr(players, name):
        setattr(players, name, copy)
    if hasattr(lyrics, name):
        setattr(lyrics, name, copy)
cache = scratch / "cache-mars-media"
lyrics.LYRICS, sponsorblock.NON_MUSIC = cache / "lyrics", cache / "nonmusic"


def offline(url):
    raise urllib.error.URLError("the probe never fetches")


REPLAY = os.environ.get("MARS_CORE_HTTP_REPLAY")


def replayed(url):
    """The recorded answers (compare_media.py --fake gives core and probe the same)."""
    p = Path(REPLAY) / f"{hashlib.sha1(url.encode()).hexdigest()}.json"
    if not p.exists():
        raise urllib.error.URLError(f"not recorded: {url}")
    r = json.loads(p.read_text())
    if r["status"] == 200:
        return r["body"].encode()
    if r["status"] is None:
        raise urllib.error.URLError(r.get("error", "offline"))
    raise urllib.error.HTTPError(url, r["status"], "recorded", None, None)


for mod in (common, lyrics, sponsorblock):
    mod.download = replayed if REPLAY else offline

P = players.Players(keep_clock=False)
LYRICS = {}


def sample():
    cur = P.current()
    out = {"t": time.time(), "tabs": [], "now": None, "lyrics": None}
    for p in P.shown():
        out["tabs"].append({"id": p.props.player_instance, "identity": players.identity(p),
                            "title": lyrics.display_names(P.track(p))[0]})
    if cur:
        info = P.track(cur)
        if info["title"]:
            title, sub = lyrics.display_names(info)
            out["now"] = {"player": cur.props.player_instance, "status": cur.props.playback_status.value_nick.capitalize(),
                          "title": title, "subtitle": sub, "bar_label": bar.bar_label(info), "identity": players.identity(cur),
                          "length": info["length"] or None, "position": P.position(cur),
                          "can": {"play": cur.props.can_play, "pause": cur.props.can_pause, "next": cur.props.can_go_next,
                                  "previous": cur.props.can_go_previous, "seek": cur.props.can_seek}}
            shown = SimpleNamespace(lock=None, bars={}, players=P, media=None, show_media=lambda _bar: None)
            bar_panel.BarPanel.on_players(shown)
            out["now"]["bar_tooltip"] = shown.media[2] if shown.media else None
            key = lyrics.lyrics_key(info)
            if key not in LYRICS:
                LYRICS[key] = lyrics.find_lyrics(dict(info))
            found, cuts = LYRICS[key]
            kind = "missing" if not found else "plain" if "plain" in found else "words" if found.get("words") else "synced"
            out["lyrics"] = {"key": key, "state": kind, "count": len(found.get("synced") or found.get("plain") or []) if found else 0}
    print(json.dumps(out, ensure_ascii=False), flush=True)
    return True


ctx = GLib.MainContext.default()
while True:
    end = time.time() + every
    while time.time() < end:
        ctx.iteration(False)
        time.sleep(0.02)
    sample()
