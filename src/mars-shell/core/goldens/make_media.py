#!/usr/bin/env python3
"""Goldens for the media module, from today's Python (INTERFACE.md 7.1).

    python3 -I goldens/make_media.py      (from core/; writes goldens/media.jsonl)

  - names: display_names, bar_label, lyrics_query, clean_title, title_parts, youtube_id and
    thumb, a file URL's name, song_name, the stream helpers, clip, over a corpus of
    upload titles (YouTube, label uploads with " | ", Hindi, Spotify, files)
  - lrc / yrc / lines: parse_lrc, parse_yrc, even, tidy, credit, vocabulary, another_version,
    lines_agree, word_rows, timed_to_video, to_song / to_video, over the recorded NetEase and
    LRCLIB answers and made-up edges
  - fetch: find_lyrics for the recorded tracks (media_tracks.py) through the replayed HTTP
    (media_http.py: daemon/tests/fixtures/http), at several lengths; a second look from the
    cache; offline (nothing recorded): nothing, and nothing cached
  - players: players.Players driven over fake players (Playerctl's manager and players
    replaced, keeping its order: names sorted, each one prepended), time frozen and moved:
    players appearing, going, playing, pausing, new tracks, seeks, another process's choice,
    the panel's ticks; after each, the shown player, the choice file, the track, the
    position, every Position the player was asked and what it said, the memory files
"""

import json
import random
import urllib.parse as urllib_parse
import shutil
import sys
import tempfile
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
sys.path.insert(0, str(HERE))
warnings.simplefilter("ignore")

import gi

gi.require_version("Playerctl", "2.0")
from gi.repository import GLib

from mars_shell.panels.media import bar, common, lyrics, players, sponsorblock
import media_http
from media_tracks import TRACKS

TMP = Path(tempfile.mkdtemp())
R = random.Random(20261114)
OUT = []


def emit(case):
    OUT.append(json.dumps(case, ensure_ascii=False))


def jsonable(x):
    return json.loads(json.dumps(x))


TITLES = [
    ("Luis Fonsi - Despacito ft. Daddy Yankee", "LuisFonsiVEVO", "", "https://www.youtube.com/watch?v=kJQP7kiw5Fk"),
    ("Kesariya - Lyrical | Brahmāstra | Ranbir Kapoor | Alia Bhatt | Pritam | Arijit Singh", "Sony Music India", "",
     "https://www.youtube.com/watch?v=BddP6PYo2gs"),
    ("Taaron Ke Shehar | Neha Kakkar, Jubin Nautiyal | Jaani | Sunny K | Bhushan Kumar", "T-Series", "",
     "https://youtu.be/abcdefghijk"),
    ("Kahani Suno 2.0 - Full Song | Kaifi Khalil | Official Video", "Kaifi Khalil", "", "https://youtu.be/AAAAAAAAAAA"),
    ("Lyrical : Tum Hi Ho | Aashiqui 2 | Aditya Roy Kapur, Shraddha Kapoor | Arijit Singh", "T-Series", "",
     "https://www.youtube.com/watch?v=Umqb9KENgmk&t=10"),
    ("Pasoori | Ali Sethi x Shae Gill | Coke Studio | Season 14", "Coke Studio Pakistan", "",
     "https://www.youtube.com/watch?v=5Eqb_-j3FDA"),
    ("Coke Studio | Season 14 | Pasoori | Ali Sethi x Shae Gill", "Coke Studio", "", "https://m.youtube.com/watch?v=5Eqb_-j3FDA"),
    ("Queen – Bohemian Rhapsody (Official Video Remastered)", "Queen Official", "", "https://www.youtube.com/watch?v=fJ9rUzIMcZQ"),
    ("Ed Sheeran - Shape of You (Official Music Video)", "Ed Sheeran", "", "https://www.youtube.com/watch?v=JGwWNGJdvx8"),
    ("BAD BUNNY x DRAKE - MÍA (Video Oficial)", "Bad Bunny", "", "https://www.youtube.com/watch?v=OSUxrSe5GbI"),
    ("Daft Punk - Get Lucky (Official Audio) ft. Pharrell Williams, Nile Rodgers", "DaftPunkVEVO", "",
     "https://www.youtube.com/watch?v=5NV6Rdv1a3I"),
    ("Kun Faya Kun Full Video Song Rockstar | Ranbir Kapoor | A.R. Rahman", "T-Series", "", "https://youtu.be/T94PHkuydcw"),
    ("Video Song - Kun Faya Kun", "Saregama Music", "", "https://youtu.be/T94PHkuydcw"),
    ("Chaiyya Chaiyya - Full Video | Dil Se | Shah Rukh Khan", "Saregama Music", "", "https://youtu.be/PQmrmVs10X8"),
    ("Arijit Singh - Kesariya (Lyrics) [4K]", "Arijit Singh - Topic", "", "https://youtu.be/BddP6PYo2gs?si=xyz"),
    ("Song Name (Colour Coded Lyrics)", "", "", "https://youtube.com/watch?v=short"),
    ("Malang Sajna - Lyrical | Sachet-Parampara | Adil Shaikh, Kumaar | Bhushan Kumar", "T-Series", "",
     "https://www.youtube.com/watch?feature=share&v=Wv7rmnjvjBE"),
    ("Bohemian Rhapsody - Remastered 2011", "Queen", "A Night At The Opera", "https://open.spotify.com/track/7tF"),
    ("Hotel California - 2013 Remaster", "Eagles", "Hotel California", ""),
    ("Shape of You (feat. Someone) [Remastered]", "Ed Sheeran", "÷", ""),
    ("Imagine - Remastered 2010 Version", "John Lennon", "", ""),
    ("Sweet Child O' Mine - Live", "Guns N' Roses", "", ""),
    ("Yesterday - Mono", "The Beatles", "Help!", ""),
    ("", "Someone", "", "file:///home/u/Music/My%20Song%20%282024%29.flac"),
    ("Straße (Official Video)", "Künstler", "", "https://www.youtube.com/watch?v=STRASSE1234"),
    ("तुम ही हो | आशिक़ी 2", "T-Series", "", "https://youtu.be/hindi123456"),
    ("Song | Episode 3 | Show Official", "Show Official", "", "https://youtu.be/episode1234"),
    ("A | B", "", "", "https://youtu.be/abcdefghijk"),
    ("Just a title", "", "", "https://example.com/watch?v=abcdefghijk"),
    ("Title - Lyrics Video", "Uploader", "", "https://youtu.be/lyricsvideo"),
    ("Full Audio: Tere Bina", "Saregama", "", "https://youtu.be/fullaudio12"),
    ("Tere Bina Full Song", "Saregama", "", "https://youtu.be/fullaudio12"),
    ("Tere Bina - From \"Guru\"", "Sony Music India", "", "https://youtu.be/fromguru123"),
    ("Hey  -  Jude", "The Beatles", "", ""),
    ("(Official Video)", "X", "", "https://youtu.be/onlynoise12"),
    ("Song – Official M/V", "Band VEVO", "", "https://youtu.be/emdash12345"),
    ("Some Song (HD)", "Uploader", "", "https://youtu.be/hdhdhdhdhd1"),
    ("Another [HQ Audio]", "Uploader", "", "https://youtu.be/hqhqhqhqhq1"),
]
URLS = ["https://youtu.be/", "https://youtu.be/abc", "https://youtu.be/abcdef", "https://youtu.be/abcdefghijklmnopqrstu",
        "https://www.youtube.com/watch?v=", "https://www.youtube.com/watch?v=ab+cdefg", "https://YOUTUBE.com/watch?v=abcdefg",
        "https://music.youtube.com/watch?v=abcdefghijk&list=x", "https://notyoutube.com/watch?v=abcdefghijk",
        "https://www.youtube.com.evil/watch?v=abcdefghijk", "https://www.youtube.com/embed/abcdefghijk",
        "https://youtu.be/abc;params", "youtube.com/watch?v=abcdefghijk", "https://user@youtu.be:443/abcdefghijk",
        "https://www.youtube.com/watch?v=abc%2Ddefghij", "file:///a/b/c.mp3", "file:///a/b/", "file:///", "",
        "https://www.youtube.com/watch?x=1&v=abcdefghijk&v=second"]


def names_cases():
    for title, artist, album, url in TITLES:
        info = {"title": title, "artist": artist, "album": album, "url": url, "length": 0.0, "art": ""}
        emit({"case": "names", "info": info, "display": list(lyrics.display_names(info)), "bar": bar.bar_label(info),
              "query": list(lyrics.lyrics_query(info)), "clean": lyrics.clean_title(title),
              "parts": list(lyrics.title_parts(title, artist)), "song_name": lyrics.song_name(title),
              "folded": players.folded(title)})
    for url in URLS + [t[3] for t in TITLES]:
        meta = {"xesam:url": url}
        emit({"case": "url", "url": url, "id": common.youtube_id(url), "thumb": common.youtube_thumb(url),
              "file_title": players.track(SimpleNamespace(props=SimpleNamespace(metadata=GLib.Variant(
                  "a{sv}", {"xesam:url": GLib.Variant("s", url)}))))["title"] if meta else ""})
    streams = [("(3) Despacito - YouTube — Zen", "Despacito"), ("Despacito - YouTube", "Despacito"),
               ("(12+) Song - YouTube", ""), ("YouTube", "Despacito"), ("despacito", "DESPACITO!"), ("", "x"),
               ("Kesariya Lyrical - YouTube", "Kesariya - Lyrical"), ("(3)Song", "Song")]
    for name, title in streams:
        suffix = players.wrapping(name, title)
        emit({"case": "stream", "name": name, "title": title, "same": players.same_source(name, title),
              "wrapping": suffix, "stream_title": players.stream_title(name, suffix),
              "stream_title_plain": players.stream_title(name)})
    for text in ["short", "exactly eighteen ch", "a much longer tab title than fits", "trailing space here   x",
                 "ünïcödé wörds that are long"]:
        emit({"case": "clip", "text": text, "out": common.clip(text, 18)})


def recorded(url_part):
    for f in sorted(media_http.FIXTURES.glob("*.json")):
        r = json.loads(f.read_text())
        if url_part in r["url"] and r["status"] == 200:
            yield r


def lines_cases():
    bodies = []
    for r in recorded("song/lyric"):
        d = json.loads(r["body"])
        bodies.append(((d.get("yrc") or {}).get("lyric") or "", (d.get("lrc") or {}).get("lyric") or ""))
    lrcs = []
    for r in recorded("lrclib.net"):
        for x in json.loads(r["body"])[:6]:
            if x.get("syncedLyrics"):
                lrcs.append(x["syncedLyrics"])
    edges = ["[00:01.00]a\n[00:01.00]b\n[01:02.5][00:00.10]twice\n[xx]tag only\nno stamp\n[3:4]short",
             "[00:10.00]Hello ^ hola\n[00:12.00]\n[00:15.00] spaced \r\n[00:20.00]end [00:21.00]sep"]
    for text in edges + lrcs[:8]:
        emit({"case": "lrc", "text": text, "out": jsonable(lyrics.parse_lrc(text))})
    yrc_edges = ["[100,2000](100,500,0)Hel(600,500,0)lo (1100,900,0)world\n[3000,900](3000,300,0)作词 : 某人\n"
                 "[4000,900](4000,300,0)Artist: Queen\n[5000,1](5000,1,0)a(5001,1,0)b(5002,1,0)c\n"
                 "[6000,10](6000,10,-1)neg\nnot a line\n[7000,5]()empty"]
    for yrc, lrc in [(y, "") for y in yrc_edges] + bodies:
        timed = lyrics.parse_yrc(yrc)
        emit({"case": "yrc", "text": yrc, "out": jsonable(timed), "even": [lyrics.even(w) for _, w in timed],
              "sung": lyrics.sung(timed)})
        if lrc:
            plain = lyrics.parse_lrc(lrc)
            emit({"case": "tidy", "lines": [t for _, t in plain],
                  "out": [lyrics.tidy(t) for _, t in plain], "credit": [lyrics.credit(t) for _, t in plain]})
    for t in ["作词 : 张三", "Artist: Queen", "Mixing Engineer : Mark Stent", "it's 4:00 a.m.", "制作人：李四",
              "Lead Vocals:", "a b c d e: no", "  Producer ： X", "Is this the real life?", "( Eh ) lejo ', dime"]:
        emit({"case": "credit", "text": t, "out": lyrics.credit(t), "tidy": lyrics.tidy(t), "squash": lyrics.squash(t)})
    for text in ["Hello (yeah) wörld café", "Ünïcödé Straße ﬁne", "a bb ccc dddd", "तुम ही हो, आशिक़ी", "한국어 노래 가사"]:
        emit({"case": "vocabulary", "text": text, "out": sorted(lyrics.vocabulary([text]))})
    timed_sets = [lyrics.parse_yrc(y) for y, _ in bodies if y]
    timed_sets.append(lyrics.parse_yrc("[0,1000](0,1000,0)one (500,500,0)two\n[7000,1000](7000,1000,0)after "
                                       "(7400,300,0)six\n[12900,500](12900,500,0)under"))
    lrc_sets = [lyrics.parse_lrc(t) for t in lrcs[:6]]
    cuts_sets = [[], [(0.0, 12.5)], [(0.5, 8.0), (200.0, 215.0)]]
    lrc_sets.append([])
    emit({"case": "sets", "timed": jsonable(timed_sets), "lrc": jsonable(lrc_sets)})
    for ti, timed in enumerate(timed_sets):
        for li, lrc in enumerate(lrc_sets):
            for cuts in cuts_sets:
                emit({"case": "pair", "lrc": li, "timed": ti, "cuts": cuts,
                      "agree": lyrics.lines_agree(lrc, timed, cuts), "another": lyrics.another_version(lrc, timed)})
        for li in list(range(3)) + [len(lrc_sets) - 1]:
            for words_timed in (True, False):
                emit({"case": "rows", "timed": ti, "lrc": li, "words_timed": words_timed,
                      "out": jsonable(lyrics.word_rows(timed, 200.5, lrc_sets[li], words_timed))})
    for li, lrc in enumerate(lrc_sets[:-1]):
        for length in (180.0, 240.0, 300.0):
            for cuts in cuts_sets:
                ly = {"synced": lrc, "duration": R.choice([0, length - 12.5, length, 230])}
                emit({"case": "timed_to_video", "lrc": li, "duration": ly["duration"], "length": length, "cuts": cuts,
                      "out": lyrics.timed_to_video(ly, length, cuts)})
    for cuts in cuts_sets:
        for t in (0, 0.5, 5, 8, 12.5, 13, 100, 200, 207, 215, 300):
            emit({"case": "clock", "t": t, "cuts": cuts, "song": sponsorblock.to_song(t, cuts),
                  "video": sponsorblock.to_video(t, cuts)})


def sponsor_cases():
    """non_music over made-up SponsorBlock answers (a temp replay dir): touching and
    overlapping spans merge; the fallback categories only without music_offtopic; other
    videos with the same prefix ignored; 404; an answer of another shape."""
    import hashlib
    clock = 1_794_600_000.0
    sponsorblock.time = SimpleNamespace(time=lambda: clock)
    replay = TMP / "sb"
    replay.mkdir()
    saved = media_http.FIXTURES
    media_http.FIXTURES = replay
    media_http.patch(False)
    variants = [
        [{"category": "music_offtopic", "segment": [10, 20]}, {"category": "music_offtopic", "segment": [20, 30]},
         {"category": "intro", "segment": [0, 5]}],
        [{"category": "selfpromo", "segment": [0.0, 12.5]}, {"category": "sponsor", "segment": [5, 15.25]},
         {"category": "filler", "segment": [40, 50]}, {"category": "outro", "segment": [200, 210]}],
        [{"category": "interaction", "segment": [3, 4]}],
        [{"category": "music_offtopic", "segment": [50, 60]}, {"category": "music_offtopic", "segment": [55, 58]},
         {"category": "music_offtopic", "segment": [59.5, 70]}],
    ]
    for n, segs in enumerate(variants + ["404", "shape"]):
        vid = f"vidvidvid{n:02d}"
        url = f"https://www.youtube.com/watch?v={vid}"
        prefix = hashlib.sha256(vid.encode()).hexdigest()[:4]
        q = urllib_parse.urlencode({"categories": json.dumps(["music_offtopic", *sponsorblock.FALLBACK_CUTS])})
        api = f"{sponsorblock.SPONSORBLOCK}{prefix}?{q}"
        if segs == "404":
            answer = {"url": api, "status": 404}
        elif segs == "shape":
            answer = {"url": api, "status": 200, "body": "not json"}
        else:
            body = [{"videoID": "someotherid", "segments": [{"category": "music_offtopic", "segment": [1, 2]}]},
                    {"videoID": vid, "segments": segs}]
            answer = {"url": api, "status": 200, "body": json.dumps(body)}
        media_http.path_of(api).write_text(json.dumps(answer))
        sponsorblock.NON_MUSIC = TMP / f"sbcache{n}"
        out = sponsorblock.non_music(url)
        cached = sorted(p.name for p in sponsorblock.NON_MUSIC.glob("*.json")) if sponsorblock.NON_MUSIC.exists() else []
        emit({"case": "sponsor", "url": url, "answer": answer, "now": clock, "out": jsonable(out), "cached": cached})
    media_http.FIXTURES = saved


def synthetic_fetch_cases():
    """fetch_lyrics over made-up LRCLIB answers (NetEase not answering: not cached): the
    synced version by whom the title names wins over a closer length; plain likewise."""
    clock = [1_794_600_000.0]
    lyrics.time = SimpleNamespace(time=lambda: clock[0])
    replay = TMP / "synthetic"
    replay.mkdir()
    saved = media_http.FIXTURES
    media_http.FIXTURES = replay
    media_http.patch(False)
    answers = {
        "synced": [{"artistName": "Other", "duration": 200, "syncedLyrics": "[00:01.00]first", "plainLyrics": "p1"},
                   {"artistName": "Alpha Beta & Gamma", "duration": 203, "syncedLyrics": "[00:01.00]second"},
                   {"artistName": "Alpha Beta", "duration": 230, "syncedLyrics": "[00:01.00]too long"}],
        "plain": [{"artistName": "Other", "duration": 100, "plainLyrics": "other words"},
                  {"artistName": "Alpha Beta", "duration": 50, "plainLyrics": "  named words\n\nsecond line  "}],
    }
    for kind, results in answers.items():
        info = {"title": f"Song {kind}", "artist": "Alpha Beta", "album": "", "length": 200.0, "art": "", "url": ""}
        url = f"{lyrics.LRCLIB}search?track_name={urllib_parse.quote(info['title'])}&artist_name=Alpha%20Beta"
        media_http.path_of(url).write_text(json.dumps({"url": url, "status": 200, "body": json.dumps(results)}))
        cache = TMP / f"synthetic-cache-{kind}"
        lyrics.LYRICS, sponsorblock.NON_MUSIC = cache / "lyrics", cache / "nonmusic"
        lyrics.word_timed.cache_clear()
        media_http.REQUESTS.clear()
        found, cuts = lyrics.find_lyrics(dict(info))
        emit({"case": "synthetic_fetch", "info": info, "answer": {"url": url, "status": 200, "body": json.dumps(results)},
              "now": clock[0], "lyrics": jsonable(found), "requests": list(media_http.REQUESTS)})
    media_http.FIXTURES = saved


def fetch_cases():
    clock = [1_794_600_000.0]
    lyrics.time = SimpleNamespace(time=lambda: clock[0])
    sponsorblock.time = SimpleNamespace(time=lambda: clock[0])
    for record in (False,):
        media_http.patch(record)
    cache = TMP / "cache"
    lyrics.LYRICS, sponsorblock.NON_MUSIC = cache / "lyrics", cache / "nonmusic"
    for info in TRACKS:
        for length in sorted({info["length"], info["length"] + 3, info["length"] + 30, 0.0}):
            shutil.rmtree(cache, ignore_errors=True)
            lyrics.word_timed.cache_clear()
            i = dict(info, length=length)
            media_http.REQUESTS.clear()
            found, cuts = lyrics.find_lyrics(dict(i))
            asked = list(media_http.REQUESTS)
            files = sorted(str(p.relative_to(cache)) for p in cache.rglob("*.json")) if cache.exists() else []
            media_http.REQUESTS.clear()
            again, _ = lyrics.find_lyrics(dict(i))
            emit({"case": "fetch", "info": i, "now": clock[0], "lyrics": jsonable(found), "cuts": jsonable(cuts),
                  "requests": asked, "files": files, "again": jsonable(again), "again_requests": list(media_http.REQUESTS),
                  "key": lyrics.lyrics_key(i)})
    shutil.rmtree(cache, ignore_errors=True)
    lyrics.word_timed.cache_clear()
    saved = media_http.FIXTURES
    media_http.FIXTURES = TMP / "nothing"
    for info in TRACKS[:3]:
        found, cuts = lyrics.find_lyrics(dict(info))
        files = sorted(str(p.relative_to(cache)) for p in cache.rglob("*.json")) if cache.exists() else []
        emit({"case": "offline", "info": info, "lyrics": jsonable(found), "cuts": cuts, "files": files})
    media_http.FIXTURES = saved


PS = players.PLAYING.__class__
STATUS = {"Playing": players.PLAYING, "Paused": players.PAUSED, "Stopped": PS.STOPPED}
NOW = {"wall": 1_794_600_000.0, "mono": 5000.0}
players.time = SimpleNamespace(time=lambda: NOW["wall"], monotonic=lambda: NOW["mono"])
IDLE = []
players.GLib = SimpleNamespace(idle_add=lambda fn: IDLE.append(fn), Error=GLib.Error, SOURCE_REMOVE=False)
ASKS = []


class Fake:
    def __init__(self, instance, status, meta, mode):
        self.props = SimpleNamespace(player_instance=instance, player_name=instance.split(".")[0],
                                     playback_status=STATUS[status], metadata=variant(meta))
        self.meta = meta
        self.mode = mode
        self.base, self.t0 = R.uniform(0, 100), NOW["wall"]

    def connect(self, *_):
        return 1

    def handler_is_connected(self, _):
        return True

    def true_pos(self):
        playing = self.props.playback_status == players.PLAYING
        return self.base + ((NOW["wall"] - self.t0) if playing else 0.0)

    def get_position(self):
        if self.mode == "error":
            ASKS.append(None)
            raise GLib.Error("no position")
        if self.mode == "frozen":
            pos = 0.0
        elif self.mode == "stale":
            pos = self.base
        elif self.mode == "drops" and R.random() < 0.4:
            pos = 0.0
        else:
            pos = self.true_pos()
        us = int(pos * 1e6)
        ASKS.append(us / 1e6)
        return us


def variant(meta):
    out = {}
    for k, v in meta.items():
        if isinstance(v, list):
            out[k] = GLib.Variant("as", v)
        elif isinstance(v, bool):
            out[k] = GLib.Variant("b", v)
        elif isinstance(v, int):
            out[k] = GLib.Variant("x", v)
        elif isinstance(v, float):
            out[k] = GLib.Variant("d", v)
        else:
            out[k] = GLib.Variant("s", v)
    return GLib.Variant("a{sv}", out)


class Manager:
    def __init__(self, names):
        self.props = SimpleNamespace(player_names=sorted(names), players=[])

    def connect(self, *_):
        return 1

    def manage_player(self, p):
        self.props.players.insert(0, p)


REGISTRY = {}
players.Playerctl = SimpleNamespace(PlayerManager=lambda: MANAGER[0], Player=SimpleNamespace(new_from_name=lambda n: REGISTRY[n]))
MANAGER = [None]


def random_meta(instance):
    kind = R.random()
    vid = R.choice(["kJQP7kiw5Fk", "BddP6PYo2gs", "abcdefghijk"])
    if kind < 0.3:
        return {"xesam:title": R.choice(["Despacito", "Kesariya", "Song A"]), "xesam:artist": [R.choice(["Fonsi", "Arijit"])],
                "mpris:length": R.choice([282_000_000, 268_500_000, 0]),
                "mpris:artUrl": R.choice(["", "https://i.scdn.co/image/x", "file:///tmp/none.png"]),
                "xesam:url": R.choice(["", f"https://www.youtube.com/watch?v={vid}"])}
    if kind < 0.45:
        return {"xesam:title": "Browser tab", "xesam:url": f"https://www.youtube.com/watch?v={vid}"}
    if kind < 0.55:
        return {"xesam:url": "file:///home/u/Videos/My%20Clip.mkv", "mpris:length": 61_000_000}
    if kind < 0.6:
        return {}
    if kind < 0.7:
        return {"xesam:title": "Solo", "xesam:artist": "Single String Artist", "mpris:length": 200.5e6, "xesam:album": "LP"}
    return {"xesam:title": f"Track {R.randrange(5)}", "xesam:artist": ["A", "B"], "mpris:length": R.randrange(60, 400) * 1_000_000,
            "mpris:artUrl": R.choice(["", "https://x/y.jpg"]), "xesam:url": ""}


def files_of(files):
    out = {}
    for name in ("choice", "known", "clock"):
        p = files[name]
        try:
            text = p.read_text()
        except OSError:
            text = None
        out[name] = text if name == "choice" or text is None else json.loads(text)
    return out


def players_cases(runs):
    for run in range(runs):
        d = TMP / f"run{run}"
        d.mkdir(parents=True)
        files = {"choice": d / "mars-media-player", "known": d / "mars-media-tracks.json", "clock": d / "mars-media-clock.json"}
        players.CHOICE, players.KNOWN, players.CLOCK = files["choice"], files["known"], files["clock"]
        common.CHOICE = files["choice"]
        if R.random() < 0.3:
            files["choice"].write_text("spotify")
        REGISTRY.clear()
        IDLE.clear()
        start = []
        for name in R.sample(["spotify", "firefox.instance_1_2", "chromium.instance9", "mpv", "vlc"], R.randrange(0, 4)):
            REGISTRY[name] = Fake(name, R.choice(["Playing", "Paused", "Stopped"]), random_meta(name),
                                  R.choice(["honest", "honest", "frozen", "drops", "error"]))
            start.append({"instance": name, "status": R.choice(["Playing", "Paused", "Stopped"]), "meta": REGISTRY[name].meta})
            REGISTRY[name].props.playback_status = STATUS[start[-1]["status"]]
        MANAGER[0] = Manager(list(REGISTRY))
        shown = []
        s = players.Players(lambda: shown.append(1), keep_clock=True)
        ASKS.clear()
        while IDLE:
            IDLE.pop(0)()
        emit({"case": "players_start", "run": run, "players": start, "choice": files_of(files)["choice"],
              "now": dict(NOW), "out": players_view(s, files, None)})
        for _ in range(R.randrange(10, 35)):
            ev = players_event(s)
            ASKS.clear()
            pos = None
            if ev["e"] == "tick":
                cur = s.current()
                pos = s.position(cur) if cur else None
            while IDLE:
                IDLE.pop(0)()
            asks = list(ASKS)
            emit({"case": "players_event", "run": run, "ev": ev, "now": dict(NOW), "asks": asks,
                  "out": players_view(s, files, pos)})


def players_script():
    """A player whose Position stands still while it plays: lost just past 1.5 s of it."""
    d = TMP / "script"
    d.mkdir(parents=True)
    files = {"choice": d / "mars-media-player", "known": d / "mars-media-tracks.json", "clock": d / "mars-media-clock.json"}
    players.CHOICE, players.KNOWN, players.CLOCK = files["choice"], files["known"], files["clock"]
    common.CHOICE = files["choice"]
    REGISTRY.clear()
    IDLE.clear()
    MANAGER[0] = Manager([])
    s = players.Players(lambda: None, keep_clock=True)
    emit({"case": "players_start", "run": "script", "players": [], "choice": None, "now": dict(NOW),
          "asks": [], "out": players_view(s, files, None)})
    meta = {"xesam:title": "Stale", "mpris:length": 300_000_000}
    steps = [("appear", "mpv"), ("tick", 0.25), ("tick", 1.55), ("status", "Playing"), ("tick", 0.25)]
    for what, arg in steps:
        ASKS.clear()
        pos = None
        if what == "appear":
            REGISTRY[arg] = Fake(arg, "Playing", meta, "stale")
            REGISTRY[arg].base = 50.0
            s.on_appeared(None, arg)
            ev = {"e": "appear", "instance": arg, "status": "Playing", "meta": meta}
        elif what == "status":
            p = REGISTRY["mpv"]
            s.on_status(p, players.PLAYING)
            ev = {"e": "status", "instance": "mpv", "status": "Playing"}
        else:
            NOW["wall"] += arg
            NOW["mono"] += arg
            cur = s.current()
            pos = s.position(cur) if cur else None
            ev = {"e": "tick", "dt": arg}
        while IDLE:
            IDLE.pop(0)()
        emit({"case": "players_event", "run": "script", "ev": ev, "now": dict(NOW), "asks": list(ASKS),
              "out": players_view(s, files, pos)})


def players_view(s, files, pos):
    cur = s.current()
    info = s.track(cur) if cur else None
    return {"current": cur.props.player_instance if cur else None,
            "shown": [p.props.player_instance for p in s.shown()],
            "order": [p.props.player_instance for p in s.all()],
            "chosen": s.chosen, "track": info, "pos": pos, "files": files_of(files)}


def players_event(s):
    k = R.random()
    live = list(MANAGER[0].props.players)
    if k < 0.12 or not live:
        name = R.choice(["spotify", "firefox.instance_1_2", "chromium.instance9", "mpv", "vlc", "zen.instance_3"])
        if name in REGISTRY:
            return {"e": "noop"}
        status = R.choice(["Playing", "Paused", "Stopped"])
        meta = random_meta(name)
        REGISTRY[name] = Fake(name, status, meta, R.choice(["honest", "frozen", "drops", "error"]))
        s.on_appeared(None, name)
        return {"e": "appear", "instance": name, "status": status, "meta": meta}
    p = R.choice(live)
    i = p.props.player_instance
    if k < 0.18:
        MANAGER[0].props.players.remove(p)
        del REGISTRY[i]
        s.on_vanished(None, p)
        return {"e": "vanish", "instance": i}
    if k < 0.38:
        status = R.choice(["Playing", "Paused", "Stopped", "Playing"])
        if p.props.playback_status == players.PLAYING and status == "Playing":
            status = "Paused"
        if status == "Playing":
            p.base, p.t0 = p.true_pos(), NOW["wall"]
        p.props.playback_status = STATUS[status]
        s.on_status(p, STATUS[status])
        return {"e": "status", "instance": i, "status": status}
    if k < 0.5:
        meta = random_meta(i)
        p.meta = meta
        p.props.metadata = variant(meta)
        p.base, p.t0 = 0.0, NOW["wall"]
        s.on_metadata(p, None)
        return {"e": "metadata", "instance": i, "meta": meta}
    if k < 0.58:
        us = R.choice([0, 1_500_000, 120_000_000, 300_000_000])
        p.base, p.t0 = us / 1e6, NOW["wall"]
        s.on_seeked(p, us)
        return {"e": "seeked", "instance": i, "us": us}
    if k < 0.63:
        players.CHOICE.write_text(i)
        s.on_choice_file()
        return {"e": "choice", "instance": i}
    dt = R.choice([0.25, 0.25, 1.0, 1.0, 1.6, 2.1, 30.0, 400.0])
    NOW["wall"] += dt
    NOW["mono"] += dt
    return {"e": "tick", "dt": dt}


def main():
    names_cases()
    lines_cases()
    sponsor_cases()
    synthetic_fetch_cases()
    fetch_cases()
    players_script()
    players_cases(30)
    (HERE / "media.jsonl").write_text("\n".join(OUT) + "\n", encoding="utf-8")
    shutil.rmtree(TMP)
    print(f"{len(OUT)} cases -> {HERE / 'media.jsonl'}")


if __name__ == "__main__":
    main()
