"""What every part of mars-media shares: its files, the control commands, cover files.

No gi here: `mars-media next` (a scroll on the bar) runs only this.
"""

import hashlib
import os
import re
import subprocess
import sys
import time
import urllib.error
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlparse

RUNTIME = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp"))
CHOICE = RUNTIME / "mars-media-player"      # instance name of the player shown
KNOWN = RUNTIME / "mars-media-tracks.json"  # per player: art/length its current track had
CLOCK = RUNTIME / "mars-media-clock.json"   # per player: our own clock for its position
OFFSET = RUNTIME / "mars-media-offset.json"  # the current song's lyrics shift, so reopening (or the lock screen) keeps it
SKIP_STAMP = RUNTIME / "mars-media-skip"    # mtime = last skip, for the scroll debounce
CACHE = Path(os.environ.get("XDG_CACHE_HOME", Path.home() / ".cache")) / "mars-media"
STATE = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state")) / "mars/media.json"
CACHE_KEEP = 40      # downloaded covers kept
LOOKUPS_KEEP = 500   # cached lyrics / SponsorBlock answers kept, each
SKIP_DEBOUNCE = 0.7  # s; a touchpad scroll is a burst of events

GLYPH = "\U000F075A"  # 󰝚
ICON_PREV, ICON_NEXT = "\U000F045F", "\U000F0211"  # 󰑟 󰈑, double triangles
ICON_PLAY, ICON_PAUSE = "\U000F040A", "\U000F03E4"  # 󰐊 󰏤
ICON_LYRICS = "\U000F1022"  # 󱀢, a quote bubble


def log(msg: str) -> None:
    print(f"mars-media: {msg}", file=sys.stderr, flush=True)


def read_choice() -> str:
    try:
        return CHOICE.read_text().strip()
    except OSError:
        return ""


def clip(text: str, n: int) -> str:
    return text if len(text) <= n else text[: n - 1].rstrip() + "…"


def fmt_time(s: float) -> str:
    s = max(0, int(s))
    return f"{s // 3600}:{s // 60 % 60:02d}:{s % 60:02d}" if s >= 3600 else f"{s // 60}:{s % 60:02d}"


def control(cmd: str) -> int:
    """play-pause / next / previous on the shown player, through the playerctl CLI
    (no need to load the library for a one-shot command)."""
    if cmd in ("next", "previous"):
        try:
            if time.time() - SKIP_STAMP.stat().st_mtime < SKIP_DEBOUNCE:
                return 0
        except OSError:
            pass
        SKIP_STAMP.touch()
    name = read_choice()
    if name and subprocess.run(["playerctl", "-p", name, cmd], capture_output=True).returncode == 0:
        return 0
    return subprocess.run(["playerctl", cmd], capture_output=True).returncode


def youtube_id(url: str) -> str:
    u = urlparse(url)
    host = u.hostname or ""
    if host == "youtu.be":
        vid = u.path.strip("/")
    elif host.endswith("youtube.com"):
        vid = (parse_qs(u.query).get("v") or [""])[0]
    else:
        return ""
    return vid if re.fullmatch(r"[\w-]{6,20}", vid) else ""


def youtube_thumb(url: str) -> str:
    """The video's thumbnail, for a YouTube page that never said what its art is."""
    vid = youtube_id(url)
    return f"https://i.ytimg.com/vi/{vid}/maxresdefault.jpg" if vid else ""


def download(url: str) -> bytes:
    import urllib.request  # here: it pulls in ssl, ~4 MB the always-on bar feed never needs
    req = urllib.request.Request(url, headers={"User-Agent": "mars-media/1.0"})
    with urllib.request.urlopen(req, timeout=8) as res:
        return res.read(8 << 20)


def art_file(url: str, fetch: bool = True) -> Path | None:
    """A local path for an mpris:artUrl, downloading (blocking) web covers once."""
    if url.startswith("file://"):
        path = Path(unquote(urlparse(url).path))
        return path if path.is_file() else None
    if not url.startswith(("https://", "http://")):
        return None
    path = CACHE / hashlib.sha1(url.encode()).hexdigest()
    if path.exists():
        try:
            os.utime(path)  # prune() keeps the newest: a cover played again stays
        except OSError:
            pass
        return path
    if not fetch:
        return None
    try:
        CACHE.mkdir(parents=True, exist_ok=True)
        try:
            data = download(url)
        except urllib.error.HTTPError as e:
            if e.code != 404 or "/maxresdefault.jpg" not in url:
                raise
            data = download(url.replace("/maxresdefault.jpg", "/mqdefault.jpg"))  # older videos
        tmp = path.with_suffix(".part")
        tmp.write_bytes(data)
        tmp.rename(path)
    except OSError as e:
        log(f"cover download failed: {e}")
        return None
    prune(CACHE, CACHE_KEEP)
    return path


def prune(folder: Path, keep: int):
    """Keep only the newest `keep` files in folder (its subfolders are left alone)."""
    try:
        files = sorted((p for p in folder.iterdir() if p.is_file()), key=lambda p: p.stat().st_mtime, reverse=True)
        for old in files[keep:]:
            old.unlink(missing_ok=True)
    except OSError:
        pass
