"""The lock screen's Now Bar, One UI's, served to hyprlock.

Our hyprlock build has a canvas widget (projects/mars-lockcanvas) that shows frames
another program draws: hyprlock.conf puts one at the bottom of the screen and points it
at SOCKET. hyprlock connects only while the screen is locked, so all of this (cava too)
runs only then, in the bar feed (bar.py), which is always running anyway.

A tap on the pill opens it, springing, into the card (lockpaint.py has the look). A tap
on the lyrics button (or the cover) flips it to the lyrics; a tap anywhere else on the
canvas shuts it. (One UI also darkens the wallpaper; the canvas is only the bottom of
the screen, so that would be a dark box.)

The protocol, a line each way: hyprlock says `hello W H`, `done OFFSET` (it has shown a
frame and the buffer is free again), `down|move|up X Y`; we say `buffer PATH` once, then
`frame OFFSET W H STRIDE` per frame.
"""

import bisect
import hashlib
import math
import mmap
import os
import socket
import threading
import time
from pathlib import Path

from gi.repository import GLib

from mars_shell.shared.spring import ENTER, GLIDE, Spring

from .autosync import saved as saved_shift
from .common import CACHE, RUNTIME, art_file, control, log
from .lockpaint import LockPaint, cover_look
from .lyrics import LYRICS_LEAD, display_names, find_lyrics, load_offset, lyrics_key
from .players import PAUSED, PLAYING, Players
from .sponsorblock import to_song
from .wave import Cava

# hyprlock.conf names the socket, and can't say $XDG_RUNTIME_DIR, hence ~/.cache. The
# frames, two at a time, are shared through a file in RAM all the same (it's rewritten
# up to 60 times a second). The environment can name another socket, for tests.
SOCKET = Path(os.environ.get("MARS_MEDIA_LOCK_SOCKET", CACHE / "lock.sock"))
BUFFER = RUNTIME / f"mars-media-lock-{hashlib.sha1(bytes(SOCKET)).hexdigest()[:8]}.buf"
FPS = 60           # while something springs or glides
WAVE_FPS = 20      # while only the wave moves (as the panel's)
LYRICS_RETRY = 20  # s before asking again for lyrics a lookup failed to get (offline, say)
TAP = (14, 0.6)    # px, s: a press that moves less and lifts sooner is a tap
LOOKS_KEEP = 2     # covers kept ready (~2 MB each): this track's and the last one's
LINES_BUDGET = 0.003  # s of lyric lines laid out per idle: a frame still fits between


class LockCanvas(LockPaint):
    """The Now Bar on hyprlock's canvas: listens on SOCKET, draws frames into BUFFER
    while a hyprlock is connected, and acts on its pointer events."""

    def __init__(self, players: Players):
        self.players = players
        self.on_lock = None  # (locked: bool) -> None, when a hyprlock comes or goes (the bar's)
        self.conn = None
        self.size = (0, 0)
        self.inbox = b""
        self.map = None
        self.free: set[int] = set()
        self.clean = {}
        self.timer = 0
        self.last = self.due = 0.0
        self.open = Spring.feel(ENTER)   # 0 the pill .. 1 the card: overshoots a touch, as One UI's does
        self.flip = Spring.feel(GLIDE)   # 0 the cover .. 1 the lyrics, settling without a bounce
        self.scroll = Spring.feel(GLIDE)  # the lyrics' line, gliding toward the one being sung
        self.press = None              # (x, y, when) of a press not yet lifted
        self.drag = None               # where the seek bar is held (fraction), while it is
        self.info, self.status, self.player = None, None, None
        self.pos, self.pos_at = 0.0, 0.0  # the position, and when it was asked for
        self.art_key = object()        # (never equal to a real one: the first update loads the cover)
        self.look = {}                 # what the cover gives: surfaces and colours (cover_look)
        self.looks = {}                # the same for the last covers, by art_key: back and forth is instant
        self.names = ("", "")          # the title and subtitle, as shown
        self.texts = {}                # key -> drawn text surface, for this track
        self.times = {}                # the seek bar's times, drawn (the last few)
        self.lyrics_key, self.lyrics = None, None
        self.lines, self.lyric_times = [], []  # the lyrics' lines, and when each starts
        self.now_line = -1             # the line being sung, as of this frame
        self.cava = Cava()
        self.fetching: set[str] = set()
        try:
            SOCKET.unlink()
        except OSError:
            pass
        SOCKET.parent.mkdir(parents=True, exist_ok=True)
        self.server = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM | socket.SOCK_CLOEXEC)
        self.server.bind(str(SOCKET))
        self.server.listen(2)
        GLib.io_add_watch(self.server.fileno(), GLib.IO_IN, self.on_accept)

    @property
    def levels(self):
        return self.cava.levels

    # ── the connection ──

    def on_accept(self, *_):
        conn, _addr = self.server.accept()
        if self.conn:
            if self.alive(self.conn):
                # hyprlock makes a canvas per screen (headless outputs count): the first
                # keeps the Now Bar and the rest are turned away. They wait a second before
                # asking again; taking the newest instead had them knock each other off in
                # a loop, millions of times a minute.
                conn.close()
                return True
            self.end()  # hung up, its HUP not handled yet (hyprlock restarted its widgets)
        conn.setblocking(False)
        self.conn, self.inbox = conn, b""
        self.watch = GLib.io_add_watch(conn.fileno(), GLib.IO_IN | GLib.IO_HUP | GLib.IO_ERR, self.on_read)
        return True

    @staticmethod
    def alive(conn: socket.socket) -> bool:
        try:
            return conn.recv(1, socket.MSG_PEEK) != b""  # b"": the other end hung up
        except BlockingIOError:
            return True  # nothing to read, still there
        except OSError:
            return False

    def on_read(self, *_):
        try:
            data = self.conn.recv(65536)
        except BlockingIOError:
            return True
        except OSError:
            data = b""
        if not data:
            self.end()
            return False
        self.inbox += data
        while b"\n" in self.inbox:
            line, self.inbox = self.inbox.split(b"\n", 1)
            self.on_line(line.decode(errors="replace").split())
        return True

    def send(self, line: str):
        try:
            self.conn.sendall(line.encode() + b"\n")
        except (OSError, AttributeError):
            pass

    def on_line(self, words: list[str]):
        if not words:
            return
        kind, args = words[0], words[1:]
        if kind == "hello" and len(args) == 2:
            self.begin(int(args[0]), int(args[1]))
        elif kind == "done" and args:
            self.free.add(int(args[0]))
            self.wake()
        elif kind in ("down", "move", "up") and len(args) == 2:
            self.on_pointer(kind, float(args[0]), float(args[1]))

    def begin(self, w: int, h: int):
        """A hyprlock connected (the screen just locked): set up, shut, and draw."""
        if self.on_lock:
            self.on_lock(True)
        self.size = (w, h)
        frame = w * h * 4
        fd = os.open(BUFFER, os.O_RDWR | os.O_CREAT, 0o600)
        try:
            # emptied first: a frame redraws only where the Now Bar is (see draw), so
            # whatever an earlier lock left in the file would show around it
            os.ftruncate(fd, 0)
            os.ftruncate(fd, 2 * frame)
            self.map = mmap.mmap(fd, 2 * frame)
        finally:
            os.close(fd)
        self.free = {0, frame}
        self.clean = {}  # frame offset -> it has nothing outside the pill (see draw)
        self.open = Spring.feel(ENTER)
        self.flip = Spring.feel(GLIDE)
        self.press = self.drag = None
        if self.lyrics and not self.lyrics[0]:
            self.lyrics_key = None  # the last lookup got none: ask again, the network may be back
        self.send(f"buffer {BUFFER}")
        self.update()

    def end(self):
        """The screen unlocked: stop everything until the next lock."""
        if self.on_lock:
            self.on_lock(False)
        try:
            GLib.source_remove(self.watch)
        except (AttributeError, GLib.Error):
            pass
        try:
            self.conn.close()
        except OSError:
            pass
        self.conn = None
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0
        self.cava.run(False)
        if self.map:
            self.map.close()
            self.map = None
        try:
            BUFFER.unlink()  # two frames of RAM (tmpfs), else held until the next lock
        except OSError:
            pass
        # the surfaces (the cover's, a lyric line each) are MBs the bar's process would
        # hold for nothing until then: the next lock draws them again
        self.look, self.looks, self.texts, self.times = {}, {}, {}, {}
        self.art_key = object()
        self.free, self.clean = set(), {}
        self.fetching.clear()

    # ── what's playing ──

    def update(self):
        """Players changed (or the screen just locked): take in what's shown now."""
        if not self.conn:
            return
        player = self.players.current()
        status = player.props.playback_status if player else None
        info = self.players.track(player) if player else None
        if not (info and info["title"] and status in (PLAYING, PAUSED)):
            info = None
        if (info or {}).get("title") != (self.info or {}).get("title") or (info or {}).get("url") != (self.info or {}).get("url"):
            self.texts = {}
            self.fetching.clear()  # a cover that failed to download gets one go per track
            self.flip.target = 0.0
        if player is not self.player:
            self.texts.pop("source", None)
        self.info, self.status, self.player = info, status, player
        if info:
            self.names = display_names(info)
            art = art_file(info["art"], fetch=False)
            if art is None and info["art"].startswith(("https://", "http://")):
                self.fetch(info["art"])
            key = (str(art), art.stat().st_mtime) if art else None
            if key != self.art_key:
                self.art_key = key
                self.set_cover(key, art)
            self.look_up_lyrics(info)
            self.sample_position()
        else:
            self.open.target = 0.0
        self.cava.run(bool(info) and status == PLAYING)
        self.wake()

    def fetch(self, url: str):
        """Download a cover the panel hasn't yet, off the main loop."""
        if url in self.fetching:
            return
        self.fetching.add(url)

        def run():
            art_file(url)
            GLib.idle_add(lambda: self.update() and False)

        threading.Thread(target=run, daemon=True).start()

    def set_cover(self, key, art: Path | None):
        """The cover's surfaces (cover_look): a kept one is shown at once, any other is
        built off the main loop, and the last cover stays up until it's ready."""
        if key in self.looks:
            self.look = self.looks.pop(key)
            self.looks[key] = self.look  # newest last
            return

        def work():
            GLib.idle_add(self.got_cover, key, cover_look(art))

        threading.Thread(target=work, daemon=True).start()

    def got_cover(self, key, look: dict):
        if not self.conn:
            return GLib.SOURCE_REMOVE
        self.looks[key] = look
        while len(self.looks) > LOOKS_KEEP:
            del self.looks[next(iter(self.looks))]
        if key == self.art_key:
            self.look = look
            self.wake()
        return GLib.SOURCE_REMOVE

    def sample_position(self):
        """Ask the player where it is. A small difference from our own count is
        the player's reporting lag, not a jump: keep counting, so lines don't twitch."""
        if self.player and self.info:
            pos = self.players.position(self.player) or 0.0
            now = time.monotonic()
            if self.pos_at:
                ours = self.pos + (now - self.pos_at if self.status == PLAYING else 0.0)
                if abs(pos - ours) < 0.3:
                    pos = ours
            self.pos, self.pos_at = pos, now

    def position(self) -> float:
        """Where the track is now, without asking the player every frame."""
        if not self.info:
            return 0.0
        if time.monotonic() - self.pos_at > 1.0:
            self.sample_position()
        pos = self.pos + (time.monotonic() - self.pos_at if self.status == PLAYING else 0.0)
        return min(pos, self.info["length"]) if self.info["length"] else pos

    def look_up_lyrics(self, info: dict):
        """The panel's lyrics, the same way (the same key: its sync nudges hold)."""
        key = lyrics_key(info)
        if key == self.lyrics_key:
            return
        self.lyrics_key, self.lyrics = key, None
        offset = load_offset(key)

        def work():
            lyrics, cuts = find_lyrics(info)
            # set by hand, else what the panel's auto-sync found
            shift = offset if offset is not None else (saved_shift(key, lyrics) if lyrics else None)
            GLib.idle_add(self.got_lyrics, key, (lyrics, cuts, shift or 0.0))

        threading.Thread(target=work, daemon=True).start()

    def got_lyrics(self, key: str, found):
        if key != self.lyrics_key:
            return GLib.SOURCE_REMOVE
        self.lyrics = found
        self.texts = {k: v for k, v in self.texts.items() if not k.startswith("line")}
        lyrics = found[0]
        if lyrics:
            synced = "synced" in lyrics
            self.lines = [w for _, w in lyrics["synced"]] if synced else lyrics["plain"]
            self.lyric_times = [t for t, _ in lyrics["synced"]] if synced else []
            GLib.idle_add(self.lay_out_lines, key)
        else:
            # none: maybe there are none, maybe we were offline (just woken, say); ask again
            GLib.timeout_add_seconds(LYRICS_RETRY, self.retry_lyrics, key)
        self.wake()
        return GLib.SOURCE_REMOVE

    def lay_out_lines(self, key: str) -> bool:
        """Lay the lines out ahead of the flip (not as each first scrolls into view
        mid-glide), a few ms per idle so the bar's loop stays free, nearest the one
        being sung first."""
        if key != self.lyrics_key or not self.conn:
            return GLib.SOURCE_REMOVE
        now = self.lyric_now()
        todo = sorted((i for i in range(len(self.lines)) if f"line{i}" not in self.texts),
                      key=lambda i: abs(i - now))
        until = time.monotonic() + LINES_BUDGET
        for i in todo:
            self.line(self.lines, i)
            if time.monotonic() > until:
                return GLib.SOURCE_CONTINUE
        return GLib.SOURCE_REMOVE

    def retry_lyrics(self, key: str) -> bool:
        if key == self.lyrics_key and self.conn and self.lyrics and not self.lyrics[0]:
            self.lyrics_key = None
            self.update()
        return GLib.SOURCE_REMOVE

    def lyric_now(self) -> int:
        """The line being sung: -1 before the first."""
        if not self.lyrics or not self.lyrics[0] or "synced" not in self.lyrics[0]:
            return -1
        _lyrics, cuts, offset = self.lyrics
        return bisect.bisect_right(self.lyric_times, to_song(self.position(), cuts) - offset + LYRICS_LEAD) - 1

    # ── input ──

    def on_pointer(self, kind: str, x: float, y: float):
        if not self.info:
            return
        L = self.layout()
        sx, sy, sw, sh = L["seek"]
        if kind == "down":
            self.press = (x, y, time.monotonic())
            if self.open.target > 0.5 and sx - 10 <= x <= sx + sw + 10 and sy - 10 <= y <= sy + 34 and self.info["length"]:
                self.drag = min(1.0, max(0.0, (x - sx) / sw))
                self.wake()
        elif kind == "move":
            if self.drag is not None:
                self.drag = min(1.0, max(0.0, (x - sx) / sw))
                self.wake()
        elif kind == "up":
            press, self.press = self.press, None
            if self.drag is not None:
                self.seek(self.drag * self.info["length"])
                self.drag = None
                self.wake()
                return
            if press and math.hypot(x - press[0], y - press[1]) < TAP[0] and time.monotonic() - press[2] < TAP[1]:
                self.tap(press[0], press[1])

    def tap(self, x: float, y: float):
        L = self.layout()

        def inside(rect, pad=0):
            rx, ry, rw, rh = rect
            return rx - pad <= x <= rx + rw + pad and ry - pad <= y <= ry + rh + pad

        opened = self.open.target > 0.5
        for kind, cmd in (("previous", "previous"), ("play", "play-pause"), ("next", "next")):
            cx, cy = L[kind][1 if opened else 0]
            r = 60 if opened else 48
            if abs(x - cx) <= r and abs(y - cy) <= r:
                threading.Thread(target=control, args=(cmd,), daemon=True).start()  # (playerctl: ~10 ms)
                return
        bx, by = L["lyrics"]
        if opened and abs(x - bx) <= 32 and abs(y - by) <= 30:
            self.flip.target = 0.0 if self.flip.target > 0.5 else 1.0
            self.wake()
            return
        if not opened:
            if inside(L["pill"]):
                self.open.target = 1.0
                self.wake()
        elif inside(L["card"]):
            self.flip.target = 0.0 if self.flip.target > 0.5 else 1.0
            self.wake()
        else:
            self.open.target = 0.0
            self.flip.target = 0.0
            self.wake()

    def seek(self, pos: float):
        if self.player:
            try:
                self.player.set_position(int(pos * 1e6))
                self.players.seeked(self.player, pos)
            except GLib.Error as e:
                log(f"seek: {e.message}")
            self.pos, self.pos_at = pos, time.monotonic()

    # ── frames ──

    def wake(self):
        """Something changed: draw a frame soon (on the beat, if frames were only waiting
        for hyprlock), and keep drawing while anything moves."""
        if self.conn and not self.timer:
            now = time.monotonic()
            self.last = now
            self.due = max(self.due, now)
            self.timer = GLib.timeout_add(max(1, round((self.due - now) * 1000)), self.tick)

    def tick(self) -> bool:
        if not self.free:
            # both frames still with hyprlock (its display off, say): nothing to draw into,
            # so wait for its `done` (wake) instead of ticking for nothing
            self.timer = 0
            self.due += 1 / FPS
            return GLib.SOURCE_REMOVE
        now = time.monotonic()
        dt, self.last = min(now - self.last, 0.05), now
        moving = self.open.step(dt) | self.flip.step(dt)
        self.now_line = now_line = self.lyric_now()
        self.scroll.target = now_line
        if self.flip.value <= 0.01 or abs(self.scroll.value - now_line) > 3:  # unseen, or a seek: no glide
            self.scroll.value, self.scroll.speed = float(now_line), 0.0
        elif self.scroll.step(dt):
            moving = True
        waving = self.cava.step(dt)
        self.draw()
        if moving or self.drag is not None:
            fps = FPS
        elif waving or (self.open.value > 0.5 and self.status == PLAYING):
            fps = WAVE_FPS
        else:
            self.timer = 0
            return GLib.SOURCE_REMOVE
        # on a steady beat: the next frame is due 1/fps after this one was, however
        # long drawing it took (a late one isn't caught up on, it's just next)
        self.due = max(self.due + 1 / fps, time.monotonic() + 0.002)
        if self.due - now > 1.5 / fps:
            self.due = now + 1 / fps
        self.timer = GLib.timeout_add(max(1, round((self.due - time.monotonic()) * 1000)), self.tick)
        return GLib.SOURCE_REMOVE

    def draw(self):
        import cairo
        w, h = self.size
        offset = self.free.pop()
        surface = cairo.ImageSurface.create_for_data(memoryview(self.map)[offset:offset + w * h * 4],
                                                     cairo.FORMAT_ARGB32, w, h, w * 4)
        cr = cairo.Context(surface)
        # Shut and still, only the pill changes (its wave): redraw just that, if this
        # buffer (one of two) holds nothing else either. A full frame is ~4 MB to clear.
        shut = self.open.value == 0 and self.open.target == 0 and self.flip.value == 0
        L = self.layout()
        px, py, pw, ph = L["pill"]
        if shut and self.clean.get(offset):
            cr.rectangle(px - 4, py - 4, pw + 8, ph + 8)
        else:  # opening or open: the pill and the card, and where the spring may overshoot
            cx_, cy_, cw, ch = L["card"]
            x0, y0 = min(px, cx_) - 40, min(py, cy_) - 40
            cr.rectangle(x0, y0, max(px + pw, cx_ + cw) + 40 - x0, h - y0)
        cr.clip()
        self.clean[offset] = shut
        cr.set_operator(cairo.OPERATOR_CLEAR)
        cr.paint()
        cr.set_operator(cairo.OPERATOR_OVER)
        if self.info and self.look:
            self.paint(cr)
        surface.flush()
        del cr, surface
        self.send(f"frame {offset} {w} {h} {w * 4}")
