"""The non-music stretches of a YouTube music video (SponsorBlock), and the clock that
leaves them out: lyrics timed to the album version stay on time over a video's intro.
"""

import hashlib
import json
import time
import urllib.error
import urllib.parse

from .common import CACHE, LOOKUPS_KEEP, download, log, prune, youtube_id

SPONSORBLOCK = "https://sponsor.ajay.app/api/skipSegments/"
NON_MUSIC = CACHE / "nonmusic"
NON_MUSIC_TTL = 6 * 3600  # s; segments get submitted over time
# Used only when a video has no "music_offtopic" segments. Leaves out "filler" (a
# music video's dance break) and "interaction"/"preview" (they sit over music).
FALLBACK_CUTS = ("intro", "outro", "selfpromo", "sponsor")


def non_music(url: str) -> list[tuple[float, float]]:
    """Blocking. The non-music stretches of a YouTube music video (a label's intro
    like Saregama's Carvaan jingle, a skit, the outro) as sorted, merged (start,
    end) pairs. They're SponsorBlock's crowd-sourced "music_offtopic" segments,
    the ones YouTube Music skippers and Morphe/ReVanced use, else the video's
    intro/outro/self-promotion/sponsor segments. Asked for by the first
    4 hex digits of the video ID's SHA-256, so SponsorBlock never learns which
    video it is."""
    vid = youtube_id(url)
    if not vid:
        return []
    cached = NON_MUSIC / f"{vid}.json"
    try:
        hit = json.loads(cached.read_text())
        if time.time() - hit["at"] < NON_MUSIC_TTL:
            return [tuple(seg) for seg in hit["segments"]]
    except (OSError, ValueError, KeyError):
        pass
    prefix = hashlib.sha256(vid.encode()).hexdigest()[:4]
    query = urllib.parse.urlencode({"categories": json.dumps(["music_offtopic", *FALLBACK_CUTS])})
    try:
        videos = json.loads(download(f"{SPONSORBLOCK}{prefix}?{query}"))
    except urllib.error.HTTPError as e:
        if e.code != 404:  # 404: nothing for any video with this prefix
            log(f"SponsorBlock: {e}")
            return []
        videos = []
    except (OSError, ValueError) as e:
        log(f"SponsorBlock: {e}")
        return []  # offline: don't cache
    segs = [seg for v in videos if v.get("videoID") == vid for seg in v.get("segments", [])]
    picked = [seg for seg in segs if seg.get("category") == "music_offtopic"]
    if not picked:  # nobody filed it as non-music; a label's jingle often goes in as "selfpromo"
        picked = [seg for seg in segs if seg.get("category") in FALLBACK_CUTS]
    spans = sorted(tuple(seg["segment"]) for seg in picked)
    merged: list[list[float]] = []
    for a, b in spans:  # several people's submissions can overlap
        if merged and a <= merged[-1][1]:
            merged[-1][1] = max(merged[-1][1], b)
        else:
            merged.append([a, b])
    try:
        NON_MUSIC.mkdir(parents=True, exist_ok=True)
        cached.write_text(json.dumps({"at": time.time(), "segments": merged}))
    except OSError:
        pass
    prune(NON_MUSIC, LOOKUPS_KEEP)
    return [tuple(seg) for seg in merged]


def to_song(t: float, cuts: list) -> float:
    """Video time -> time into the music, leaving the non-music sections out."""
    cut = 0.0
    for a, b in cuts:
        if t <= a:
            break
        cut += min(t, b) - a
    return t - cut


def to_video(t: float, cuts: list) -> float:
    """Time into the music -> video time: the inverse of to_song."""
    for a, b in cuts:
        if t >= a:
            t += b - a
    return t
