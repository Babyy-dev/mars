"""Lyrics from LRCLIB (free, no key), and how a YouTube upload's title becomes a song's
name: what to look up, and what the panel and bar show.
"""

import hashlib
import json
import re
import time
import urllib.error
import urllib.parse

from gi.repository import GLib

from .common import CACHE, LOOKUPS_KEEP, OFFSET, download, log, prune, youtube_thumb
from .sponsorblock import non_music

LRCLIB = "https://lrclib.net/api/"
LYRICS = CACHE / "lyrics"
LYRICS_LEAD = 0.25   # s; light a line up this early, it reads as on time
LYRICS_SLACK = 4         # s a version may run longer/shorter than what's playing and still be synced
LYRICS_RETRY = 24 * 3600  # s before asking again about a track LRCLIB didn't have
NOISE = (r"official|video|audio|lyrics?|lyrical|letra|visuali[sz]er|m/?v|hd|4k|hq|remaster(?:ed)?"
         r"|colou?r coded|explicit|clean")
# A label's "Song - Lyrical (Full Version) | Film | Singers": what follows the dash is
# the upload's kind, not the song (nor is the part before it an artist).
UPLOAD_KIND = (r"\s+-\s+(?:lyrical|lyrics?(?:\s+video)?|full\s+(?:version|song|video|audio)"
               r"|(?:official\s+)?(?:lyric(?:al)?\s+)?(?:video|audio)\s+song|title\s+track"
               r"|from\s+[\"“'])\b.*$")
UPLOAD_LEAD = (r"^(?:official\s+)?(?:lyrical|lyrics?|full|video|audio)(?:\s+(?:video|song|audio))?"
               r"\s*[:|\-–]\s+")  # "Lyrical : Song", "Full Video - Song"
UPLOAD_TAIL = r"\s+(?:(?:full|video|audio|title|lyrical)\s+)?song$"  # "Song Full Song", "Song Video Song"


def clean_title(title: str) -> str:
    """A YouTube upload's song name without what the upload calls itself:
    "(Official Video)", " - Lyrical", "Lyrical : ", " Video Song"."""
    title = re.sub(rf"\s*[(\[][^)\]]*\b(?:{NOISE})\b[^)\]]*[)\]]", "", title, flags=re.I)
    title = re.sub(UPLOAD_KIND, "", title, flags=re.I)
    title = re.sub(UPLOAD_LEAD, "", title.strip(), flags=re.I)
    return re.sub(UPLOAD_TAIL, "", title, flags=re.I).strip()


def title_parts(title: str, channel: str) -> tuple[list[str], bool]:
    """A YouTube title's " | "-separated parts, and whether a show's were dropped:
    "Show | Season 2 | Song | Singers" from the channel "Show Official" is
    ["Song", "Singers"], True."""
    parts = re.split(r"\s+[|｜]\s+", title)
    if len(parts) > 2:
        channel = channel.strip().lower()
        song = [x for x in parts if not re.fullmatch(r"(?:season|series|episode|ep\.?)\s*\d+", x.strip(), re.I)
                and not (channel and x.strip().lower() in channel)]
        if 2 <= len(song) < len(parts):
            return song, True
    return parts, False


def lyrics_query(info: dict) -> tuple[str, str]:
    """(artist, title) to look up. YouTube titles carry the artist ("Artist - Song
    (Official Video) | Show"), and the channel is no artist ("artistVEVO")."""
    title, artist = info["title"], info["artist"]
    youtube = bool(youtube_thumb(info["url"]))
    parts, show = title_parts(title, artist)
    title = parts[0]
    if show:  # the show's channel is no artist; its singers are
        artist = re.split(r"\s+(?:x|&|and|feat\.?|ft\.?)\s+|\s*,\s*", parts[1], flags=re.I)[0]
    title = clean_title(title) if youtube else re.sub(
        rf"\s*[(\[][^)\]]*\b(?:{NOISE})\b[^)\]]*[)\]]", "", title, flags=re.I)
    if youtube and " - " in title:
        artist, title = title.split(" - ", 1)
    elif not youtube:  # "Song - Remastered 2011"
        title = re.sub(r"\s+-\s+[^-]*\b(?:remaster(?:ed)?|version|edit|mix|live|mono)\b.*$", "", title, flags=re.I)
    artist = re.sub(r"(?:vevo|\s+-\s+topic|\s+official)$", "", artist.split(",")[0].strip(), flags=re.I)
    title = re.sub(r"\s*[(\[]?\b(?:ft|feat)\b\.?\s.*$", "", title, flags=re.I)
    return artist.strip(), title.strip(" -")


def display_names(info: dict) -> tuple[str, str]:
    """(title, subtitle) the way a music app would show them. YouTube's
    "Artist - Song (Official Video)" by "ArtistVEVO" becomes "Song" / "Artist";
    "Song | Film | Singers" by a label's channel, "Song" / "Film · Singers"."""
    title, artist, album = info["title"], info["artist"], info["album"]
    if youtube_thumb(info["url"]):
        parts, _show = title_parts(title, artist)
        title = clean_title(parts[0])
        if len(parts) > 1:  # a label's "Song - Version | Film | Singers": no artist in the title
            artist = " · ".join(parts[1:])
        elif " - " in title:
            artist, title = title.split(" - ", 1)
        artist = re.sub(r"(?:vevo|\s+-\s+topic)$", "", artist.strip(), flags=re.I)
    sub = " · ".join(x for x in (artist.strip(), album.strip()) if x)
    return title.strip(" -") or info["title"], sub


def lrclib(path: str, **query) -> list | dict | None:
    url = LRCLIB + path + "?" + "&".join(f"{k}={urllib.parse.quote(str(v))}" for k, v in query.items())
    try:
        return json.loads(download(url))
    except urllib.error.HTTPError as e:
        if e.code == 404:
            return None
        raise


def parse_lrc(text: str) -> list[tuple[float, str]]:
    lines = []
    for raw in text.splitlines():
        stamps = re.findall(r"\[(\d+):(\d+(?:\.\d+)?)\]", raw)
        words = re.sub(r"\[[^\]]*\]", "", raw).strip()
        lines += [(int(m) * 60 + float(s), words) for m, s in stamps]
    return sorted(lines)


def lyric_markup(words: str, small: str = "smaller") -> str:
    """A line as Pango markup. Some LRCLIB uploads tack a translation on with a
    caret, "original^translation": that goes on a line of its own, below,
    smaller and not bold."""
    original, _, translation = words.partition("^")
    esc = GLib.markup_escape_text
    markup = esc(original.strip() or "♪")
    if translation.strip():
        markup += f'\n<span size="{small}" weight="normal">{esc(translation.strip())}</span>'
    return markup


def fetch_lyrics(info: dict, music: float | None = None) -> dict | None:
    """Blocking. {"synced": [(t, line), ...], "duration": s}, {"plain": [line, ...]},
    or None. Cached, misses too.

    Synced only from a version whose length matches what's playing, or `music`
    (the video minus its non-music sections), so the lines can land on time;
    other versions' lyrics come back plain. Whether the lines are timed to the
    video or to the music alone is for timed_to_video() to judge."""
    artist, title = lyrics_query(info)
    if not title:
        return None
    length = info["length"]
    said = f"{info['title']} {info['artist']}".lower()

    def named(r) -> bool:  # one of its artists is in the video's title (or is its channel)
        return any(len(name) > 3 and name in said
                   for name in re.split(r"\s*(?:,|&|\band\b)\s*", (r.get("artistName") or "").lower()))

    key = hashlib.sha1(f"{artist}\n{title}\n{round(length / 5)}\n{round((music or 0) / 5)}"
                       .lower().encode()).hexdigest()
    cached = LYRICS / f"{key}.json"
    try:
        hit = json.loads(cached.read_text())
        if hit.get("lyrics") or time.time() - hit.get("at", 0) < LYRICS_RETRY:
            return hit.get("lyrics")
    except (OSError, ValueError):
        pass
    try:
        results = lrclib("search", track_name=title, artist_name=artist) if artist else []
        if not results and artist:  # "BAD BUNNY x DRAKE": the first one is enough
            first = re.split(r"\s+(?:x|&|and|feat\.?|ft\.?)\s+", artist, flags=re.I)[0]
            if first != artist:
                results = lrclib("search", track_name=title, artist_name=first)
        if not results:
            results = lrclib("search", q=f"{artist} {title}".strip())
        if not results and artist:
            # "Song | Film | Singers" from a label's channel ("Saregama Music"): the
            # "artist" is no artist. Search the title alone, and keep only the same
            # song: its length matches, or its artist is named in the video's title.
            results = [r for r in lrclib("search", track_name=title) or []
                       if any(abs((r.get("duration") or 0) - t) <= LYRICS_SLACK for t in (length, music) if t)
                       or named(r)]
    except (OSError, ValueError) as e:
        log(f"lyrics lookup failed: {e}")
        return None  # offline: don't cache, try again next time
    results = results or []
    synced = [r for r in results if r.get("syncedLyrics")]
    targets = [t for t in (length, music) if t]

    def miss(r) -> float:  # how far its length is from what's playing (or its music)
        return min((abs((r.get("duration") or 0) - t) for t in targets), default=0)

    # two songs of one name can both fit the length: the one by whom the title names wins
    fits = sorted((r for r in synced if miss(r) <= LYRICS_SLACK), key=lambda r: (not named(r), miss(r)))
    lyrics = None
    if fits:
        lyrics = {"synced": parse_lrc(fits[0]["syncedLyrics"]), "duration": fits[0].get("duration") or 0}
    else:
        plain = next((r["plainLyrics"] for r in sorted(results, key=lambda r: not named(r))
                      if r.get("plainLyrics")), "")
        if plain.strip():
            lyrics = {"plain": plain.strip().splitlines()}
    try:
        LYRICS.mkdir(parents=True, exist_ok=True)
        cached.write_text(json.dumps({"lyrics": lyrics, "at": time.time()}))
    except OSError:
        pass
    prune(LYRICS, LOOKUPS_KEEP)
    return lyrics


def load_offset(key: str) -> float:
    try:
        saved = json.loads(OFFSET.read_text())
        return float(saved["offset"]) if saved.get("key") == key else 0.0
    except (OSError, ValueError, KeyError, TypeError):
        return 0.0


def timed_to_video(lyrics: dict, length: float, cuts: list) -> bool:
    """Are these synced lyrics timed to the video itself (someone synced them
    against this upload, intro and all), or to the music alone (an album version,
    to be read through to_song)? A length match proves little: LRCLIB has album
    LRCs filed under a video's length. So: timed to the video only if no line is
    sung inside its intro, the last line fits in the video, and the version isn't
    simply as long as the music."""
    if not cuts:
        return True
    music = length - sum(min(b, length) - a for a, b in cuts if a < length)
    sung = [t for t, words in lyrics["synced"] if words]
    if not sung:
        return True
    intro_end = cuts[0][1] if cuts[0][0] <= 1 else 0
    duration = lyrics.get("duration") or 0
    is_music_length = abs(duration - music) <= LYRICS_SLACK < abs(duration - length)
    return sung[0] >= intro_end - 0.5 and sung[-1] <= length + 1 and not is_music_length


def save_offset(key: str, offset: float):
    try:
        OFFSET.write_text(json.dumps({"key": key, "offset": offset}))
    except OSError:
        pass


def lyrics_key(info: dict) -> str:
    """Which song the lyrics (and their shift, OFFSET) belong to."""
    return f"{info['title']}\n{info['url']}\n{round(info['length'])}"


def find_lyrics(info: dict) -> tuple[dict | None, list]:
    """Blocking (a worker thread): (lyrics, cuts) for a track, where cuts are the video's
    non-music sections to read the lyrics' clock through (sponsorblock.to_song), empty
    when the lyrics are timed to this very video (its intro already in the timings)."""
    cuts = non_music(info["url"])
    length = info["length"]
    music = length - sum(min(b, length) - a for a, b in cuts if a < length)
    lyrics = fetch_lyrics(info, music if cuts else None)
    if not lyrics or "synced" not in lyrics or timed_to_video(lyrics, length, cuts):
        cuts = []
    return lyrics, cuts
