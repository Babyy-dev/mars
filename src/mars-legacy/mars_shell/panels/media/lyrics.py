"""Lyrics from LRCLIB (free, no key), each word's timing from NetEase Cloud Music where
it has the song, and how a YouTube upload's title becomes a song's name: what to look
up, and what the panel and bar show.
"""

import functools
import hashlib
import json
import re
import time
import unicodedata
import urllib.error
import urllib.parse

from gi.repository import GLib

from .common import CACHE, LOOKUPS_KEEP, OFFSET, download, log, prune, youtube_thumb
from .sponsorblock import non_music, to_video

LRCLIB = "https://lrclib.net/api/"
NETEASE = "https://music.163.com/api/"  # no key; its "yrc" lyrics time every word
LYRICS = CACHE / "lyrics"
LYRICS_LEAD = 0.25   # s; light a line up this early, it reads as on time
LYRICS_SLACK = 4         # s a version may run longer/shorter than what's playing and still be synced
LYRICS_RETRY = 24 * 3600  # s before asking again about a track LRCLIB didn't have
LYRICS_VERSION = 5        # bumped when lookups change, so cached answers are asked again
WORDS_AGREE = 0.75        # s; NetEase's lines may start this far (median) from LRCLIB's
VERSION_SLACK = 15        # s a version named in the title may run from what's playing (a video's cut)
VERSION_MISSING = 0.4     # a share of the named version's words LRCLIB lacks: it has another version
VERSION_SHARED = 0.3      # ...when at least this share it has (less: another script or language)
WORDS_EVEN = 0.25         # a share of lines spread evenly over their words (see even()) past
                          # which NetEase made the whole song's word times up
BREAK = 6.0               # s between lines that is a break: a "♪" line fills it, as in LRCLIB
# NetEase opens with its credits as lines of their own: "作词 : …", "制作人 : …"
CREDIT = re.compile(r"^\s*[\u3400-\u9fff][^:：]{0,12}[:：]")
# ...and in English, often at the end: "Artist: Queen", "Mixing Engineer : Mark Stent" (a
# space after the colon: "it's 4:00 a.m." is sung)
CREDIT_LABEL = re.compile(r"^\s*(?:[\w&'/.()-]+\s+){0,3}[\w&'/.()-]+\s*(?::(?:\s|$)|：)")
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
    # every artist named ("FloyyMenor, Cris MJ"): a collab's lyrics are filed under them all,
    # and the solo original's under the first; fetch_lyrics falls back to the first alone
    artist = re.sub(r"(?:vevo|\s+-\s+topic|\s+official)$", "", artist.strip(), flags=re.I)
    title = re.sub(r"\s*[(\[]?\b(?:ft|feat)\b\.?\s.*$", "", title, flags=re.I)
    return artist.strip(" ,"), title.strip(" -")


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


def netease(path: str, **query) -> dict:
    return json.loads(download(NETEASE + path + "?" + urllib.parse.urlencode(query)))


def song_name(text: str) -> str:
    """A name to compare two songs' by: no brackets, " - Remastered", case or punctuation."""
    text = re.sub(r"\s*[(\[].*?[)\]]", "", text)
    text = re.sub(r"\s+-\s+.*$", "", text)
    return re.sub(r"[\W_]+", "", text.casefold())


def credit(text: str) -> bool:
    """Is this line of NetEase's a credit, not sung (CREDIT, CREDIT_LABEL)?"""
    return bool(CREDIT.match(text) or CREDIT_LABEL.match(text))


def parse_yrc(text: str) -> list[tuple[float, list[tuple[float, float, str]]]]:
    """NetEase's word-timed lyrics: "[start,dur](t,d,0)Word (t,d,0)word" per line, in ms,
    as [(start, [(t, d, word), ...])] in seconds. A word keeps its trailing space."""
    lines = []
    for raw in text.splitlines():
        head = re.match(r"\[(\d+),(\d+)\]", raw)
        if not head:
            continue
        parts = re.split(r"\((\d+),(\d+),-?\d+\)", raw[head.end():])
        words = [(int(t) / 1000, int(d) / 1000, w) for t, d, w in zip(parts[1::3], parts[2::3], parts[3::3]) if w]
        line = "".join(w for _, _, w in words).strip()
        if line and not credit(line):
            lines.append((int(head[1]) / 1000, words))
    return lines


def even(words: list) -> bool:
    """Is this a line NetEase spread evenly over its words (every one as long as the
    next) instead of timing them? That's a guess, and doesn't follow the singing."""
    durations = [d for _, d, _ in words]
    return len(durations) >= 3 and max(durations) - min(durations) <= 0.002


def netease_versions(artist: str, title: str) -> list[tuple[int, float, list[str]]]:
    """Blocking: NetEase's songs of this name as (id, length, artists lowercased)."""
    found = netease("search/get", s=f"{artist} {title}".strip(), type=1, limit=10)
    want = song_name(title)
    return [(song["id"], (song.get("duration") or 0) / 1000,
             [(a.get("name") or "").lower() for a in song.get("artists") or []])
            for song in (found.get("result") or {}).get("songs") or []
            if song_name(song.get("name") or "") == want]


@functools.lru_cache(maxsize=4)  # asked twice per lookup (named_version, netease_words)
def word_timed(song_id: int) -> tuple[list, bool]:
    """Blocking: a NetEase song's lines as (lines, timed). Its word-timed lines (parse_yrc)
    when it has them and they aren't made up (see even()), timed True; or else its
    lines alone, each one a single "word" of no length, timed False."""
    found = netease("song/lyric", id=song_id, lv=1, yv=1)
    lines = parse_yrc((found.get("yrc") or {}).get("lyric") or "")
    if lines and sum(even(words) for _, words in lines) <= WORDS_EVEN * len(lines):
        return lines, True
    return [(t, [(t, 0.0, tidy(text))]) for t, text in parse_lrc((found.get("lrc") or {}).get("lyric") or "")
            if text and not credit(text)], False


def tidy(text: str) -> str:
    """NetEase's spacing around punctuation: "lejo ', dime" is "lejo', dime", "( Eh )" "(Eh)"."""
    text = re.sub(r"\s+([',.!?;:)\]])", r"\1", text)
    return re.sub(r"([(\[¿¡])\s+", r"\1", text).strip()


def netease_words(artist: str, said: str, targets: list, versions: list) -> tuple[list, float, bool] | None:
    """Blocking: NetEase's word-timed lines for this song as (lines, duration, named),
    named when one of its artists is the one asked for or is in the video's title. Only
    a version (netease_versions) whose length fits what's playing; None if there's none."""
    songs = []
    for song_id, length, names in versions:
        if not any(abs(length - t) <= LYRICS_SLACK for t in targets):
            continue
        named = any(len(n) > 2 and (n in said or n in artist.lower()) for n in names)
        songs.append((not named, song_id, length))
    for unnamed, song_id, length in sorted(songs)[:2]:
        lines, timed = word_timed(song_id)
        if timed:
            return lines, length, not unnamed
    return None


def sung(lines: list) -> list[str]:
    """NetEase's lines (parse_yrc's shape) as text."""
    text = ("".join(w for _, _, w in words).strip() for _, words in lines)
    return [x for x in text if x]


def vocabulary(lines) -> set[str]:
    """The words of some lines, to compare two sources' wording by however each splits
    its lines: no ad-libs in brackets, accents, case or punctuation, none under 3 letters."""
    words = set()
    for text in lines:
        text = unicodedata.normalize("NFKD", re.sub(r"\([^)]*\)", "", text.casefold()))
        words |= {w for w in ("".join(c for c in w if c.isalnum()) for w in text.split()) if len(w) >= 3}
    return words


def another_version(lrc: list, theirs: list) -> bool:
    """Are LRCLIB's lines (lrc) another version of the song than NetEase's (theirs)? Yes
    when a share of NetEase's words aren't in LRCLIB's at all (a verse it lacks) while
    others are: none in common is another script or language, not another version.
    Words, not lines: the two split lines differently ("Is this the real life -")."""
    ours, words = vocabulary(words for _, words in lrc), vocabulary(sung(theirs))
    if not ours or not words:
        return False
    shared = len(words & ours) / len(words)
    return shared >= VERSION_SHARED and 1 - shared >= VERSION_MISSING


def named_version(lyrics: dict | None, said: str, targets: list, versions: list, cuts: list) -> dict | None:
    """Blocking: NetEase's lyrics in place of LRCLIB's synced ones that are for another
    version of the song (a solo original's, where the title names its collab). LRCLIB
    files one sync under many lengths, so its length fitting proves nothing. The version
    is NetEase's by every artist the title names, within VERSION_SLACK of what's playing:
    its lines replace LRCLIB's when they start elsewhere (lines_agree) and LRCLIB lacks a
    share of its words (another_version). Synced if its length fits (LYRICS_SLACK), plain
    otherwise. None to keep LRCLIB's."""
    lrc = lyrics["synced"] if lyrics and "synced" in lyrics else []
    by_all = sorted((-len(names), min(abs(length - t) for t in targets), song_id, length, names)
                    for song_id, length, names in versions
                    if targets and names and all(len(n) > 2 and n in said for n in names)
                    and any(abs(length - t) <= VERSION_SLACK for t in targets))
    if not lrc or not by_all:
        return None
    _, _, song_id, length, names = by_all[0]
    lines, timed = word_timed(song_id)
    if lines_agree(lrc, lines, cuts) or not another_version(lrc, lines):
        return None
    fits = any(abs(length - t) <= LYRICS_SLACK for t in targets)
    log(f"lyrics: LRCLIB's sync is another version than {' & '.join(names)}'s; "
        f"NetEase's shown {'synced' if fits else 'plain'}")
    return word_rows(lines, length, [], timed) if fits else {"plain": sung(lines)}


def lines_agree(lrc: list, timed: list, cuts: list) -> bool:
    """Do NetEase's lines start where LRCLIB's do (the same version)? NetEase times the
    music alone, and LRCLIB's may be timed to the video, its intro and all: then
    NetEase's are compared as they fall in the video, past its non-music sections."""
    times = [t for t, words in lrc if words]
    if not times or not timed:
        return False
    for place in (lambda t: t, lambda t: to_video(t, cuts)) if cuts else (lambda t: t,):
        gaps = sorted(min(abs(place(start) - t) for t in times) for start, _ in timed)
        if gaps[len(gaps) // 2] <= WORDS_AGREE:
            return True
    return False


def squash(text: str) -> str:
    return re.sub(r"\s+", "", text.casefold())


def respace(words: list, text: str) -> list:
    """The words with the spacing of `text`, the same line with the same letters
    (NetEase runs some words together: "howto love")."""
    spaced, i = [], 0
    for t, d, word in words:
        j, letters = i, len(squash(word))
        while j < len(text) and letters:
            letters -= not text[j].isspace()
            j += 1
        while j < len(text) and text[j].isspace():
            j += 1
        spaced.append((t, d, text[i:j]))
        i = j
    return spaced


def with_words(lyrics: dict | None, found: tuple | None, cuts: list) -> dict | None:
    """NetEase's word-timed lines in place of LRCLIB's, when they're trusted: they
    start where LRCLIB's synced lines do or, with none from LRCLIB, the song is by
    whom the video names. Otherwise the lyrics as they were (see word_rows)."""
    if not found:
        return lyrics
    timed, duration, named = found
    lrc = lyrics["synced"] if lyrics and "synced" in lyrics else []
    if lrc and not lines_agree(lrc, timed, cuts) or not lrc and not named:
        return lyrics
    return word_rows(timed, duration, lrc)


def word_rows(timed: list, duration: float, lrc: list, words_timed: bool = True) -> dict:
    """NetEase's lines (parse_yrc's shape) as the panel's lyrics, each line's words with it
    when they're timed (words_timed, and not spread evenly). A line LRCLIB (lrc) has with the
    same letters keeps LRCLIB's spacing (whenever it's sung). A line NetEase only spread
    evenly (even()) has no word times. A long break gets a "♪" line, when words are timed
    (without them, where a line ends is unknown)."""
    synced, words = [], []
    for n, (start, line) in enumerate(timed):
        text = "".join(w for _, _, w in line).strip()
        same = [words for t, words in lrc if squash(words) == squash(text)]
        if same:
            line, text = respace(line, same[0].strip()), same[0].strip()
        synced.append((start, text))
        words.append(line if words_timed and not even(line) else None)
        end = max(t + d for t, d, _ in line)
        if words_timed and n + 1 < len(timed) and timed[n + 1][0] - end >= BREAK:
            synced.append((end, ""))
            words.append(None)
    return {"synced": synced, "words": words, "duration": duration}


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


def fetch_lyrics(info: dict, music: float | None = None, cuts: list = ()) -> dict | None:
    """Blocking. {"synced": [(t, line), ...], "duration": s}, {"plain": [line, ...]},
    or None. Cached, misses too. Synced lines from NetEase also carry each word's
    timing: "words": [[(t, d, word), ...] per line].

    Synced only from a version whose length matches what's playing, or `music`
    (the video minus its non-music sections), so the lines can land on time;
    other versions' lyrics come back plain. Whether the lines are timed to the
    video or to the music alone is for timed_to_video() to judge. cuts: the video's
    non-music sections (see sponsorblock), for comparing NetEase's timing to LRCLIB's."""
    artist, title = lyrics_query(info)
    if not title:
        return None
    length = info["length"]
    said = f"{info['title']} {info['artist']}".lower()

    def named(r) -> int:  # how many of its artists the video's title (or its channel) names
        return len({name for name in re.split(r"\s*(?:,|;|&|•|\band\b)\s*", (r.get("artistName") or "").lower())
                    if len(name) > 3 and name in said})

    key = hashlib.sha1(f"{LYRICS_VERSION}\n{artist}\n{title}\n{round(length / 5)}\n{round((music or 0) / 5)}"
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
        if not results and artist:  # "BAD BUNNY x DRAKE", "Lady Gaga, Bruno Mars": the first one is enough
            first = re.split(r"\s*,\s*|\s+(?:x|&|and|feat\.?|ft\.?)\s+", artist, flags=re.I)[0]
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

    # two songs of one name can both fit the length: the one by whom the title names wins;
    # a collab's over its solo original's when the title names both (LRCLIB files one sync
    # under many lengths, so the length fitting better proves nothing)
    fits = sorted((r for r in synced if miss(r) <= LYRICS_SLACK), key=lambda r: (-named(r), miss(r)))
    lyrics = None
    if fits:
        lyrics = {"synced": parse_lrc(fits[0]["syncedLyrics"]), "duration": fits[0].get("duration") or 0}
    else:
        plain = next((r["plainLyrics"] for r in sorted(results, key=lambda r: -named(r))
                      if r.get("plainLyrics")), "")
        if plain.strip():
            lyrics = {"plain": plain.strip().splitlines()}
    try:
        versions = netease_versions(artist, title)
        lyrics = (named_version(lyrics, said, targets, versions, list(cuts))
                  or with_words(lyrics, netease_words(artist, said, targets, versions), list(cuts)))
    except (OSError, ValueError, KeyError, TypeError) as e:
        log(f"word timings lookup failed: {e}")
        return lyrics  # offline, or NetEase changed: don't cache, ask again next time
    try:
        LYRICS.mkdir(parents=True, exist_ok=True)
        cached.write_text(json.dumps({"lyrics": lyrics, "at": time.time()}))
    except OSError:
        pass
    prune(LYRICS, LOOKUPS_KEEP)
    return lyrics


def load_offset(key: str) -> float | None:
    """The shift set by hand for this song ([ ] or a right-click), None if there isn't one
    (0 is one: "as timed")."""
    try:
        saved = json.loads(OFFSET.read_text())
        return float(saved["offset"]) if saved.get("key") == key else None
    except (OSError, ValueError, KeyError, TypeError):
        return None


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
    lyrics = fetch_lyrics(info, music if cuts else None, cuts)
    if not lyrics or "synced" not in lyrics or timed_to_video(lyrics, length, cuts):
        cuts = []
    return lyrics, cuts
