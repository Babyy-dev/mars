"""Lyrics that find their own shift. While the panel follows a song whose lyrics are
synced, what the speakers play is recorded (the default output, as cava hears it) and the
dictation daemon's speech to text says which words were sung when ("hear" on its socket,
mars-dictate's hear.py): the model it keeps loaded anyway, in its own process, so
mars-shell stays small and its animations never wait on it. Each lyric line whose first word
was heard says how far off the lines are; once enough lines agree, that's the song's
shift, kept on disk (saved()). A shift set by hand ([ ] or a right-click) always wins.

Words are matched only near their own line (SPAN, then NEAR around the shift that
gave), so a repeated chorus can't pull the answer to another repetition, and a word
heard while the song was paused or seeking isn't used. Tried on 7 songs: a planted
shift of up to 40 s came back exact, and a song settles 30-90 s into its singing.
"""

import difflib
import hashlib
import json
import shutil
import socket
import subprocess
import threading
import time
import unicodedata

from gi.repository import GLib

from .common import CACHE, LOOKUPS_KEEP, RUNTIME, log, prune

RATE = 16000     # Hz, mono float32: what the daemon's hear takes
CHUNK = 15.0     # s of recording per request to the model
SPAN = 30.0      # s: the most a song's lyrics may be off for this to find it
NEAR = 3.0       # s: the second, closer match, around the shift the first gave
AGREE = 0.5      # s: lines this close to the shift agree with it
SETTLED = 8      # lines that must agree...
SHARE = 0.8      # ...and the share of matched lines they must be, to take the shift
GIVE_UP = 240.0  # s of recording without settling: leave the song alone
SHIFTS = CACHE / "autosync"


def song_id(key: str, lyrics: dict) -> str:
    """The song and the very lyrics shown: other lyrics for it are synced again."""
    times = [round(t, 2) for t, _ in lyrics.get("synced", [])]
    return hashlib.sha1(f"{key}\n{times}".encode()).hexdigest()


def saved(key: str, lyrics: dict) -> float | None:
    """The shift found for these lyrics before, if any (the lock screen reads it too)."""
    try:
        return float(json.loads((SHIFTS / f"{song_id(key, lyrics)}.json").read_text())["shift"])
    except (OSError, ValueError, KeyError, TypeError):
        return None


def save(sid: str, shift: float) -> None:
    try:
        SHIFTS.mkdir(parents=True, exist_ok=True)
        (SHIFTS / f"{sid}.json").write_text(json.dumps({"shift": shift, "at": time.time()}))
    except OSError:
        pass
    prune(SHIFTS, LOOKUPS_KEEP)


DAEMON = RUNTIME / "mars-dictate.sock"  # mars-dictate's daemon
HEAR_TIMEOUT = 90.0  # s an answer may take (it waits out a dictation in progress)


def available() -> bool:
    return bool(shutil.which("pw-record") and shutil.which("wpctl"))


# ── matching what was heard to the lyrics (no gi: runs on a worker thread) ──

def norm(word: str) -> str:
    word = unicodedata.normalize("NFKD", word.casefold())
    return "".join(c for c in word if c.isalnum())


def match(ref: list, spans: list, heard: list) -> list:
    """[(ref index, heard index)]: the most words matched in order (a longest common
    subsequence) where a match is the same word or a close spelling, heard inside that
    lyric word's span (lo, hi)."""
    a, b = [norm(w) for w in ref], [norm(w) for _, w in heard]
    times = [t for t, _ in heard]
    n, m = len(a), len(b)
    alike = {}  # (lyric word, heard word) -> close enough: songs repeat their words

    def same(i, j):
        x, y = a[i], b[j]
        if not x or not y or not spans[i][0] <= times[j] <= spans[i][1]:
            return False
        if x == y:
            return True
        if len(x) < 3 or min(len(x), len(y)) < 0.6 * max(len(x), len(y)):  # can't reach 0.75
            return False
        if (x, y) not in alike:
            alike[x, y] = difflib.SequenceMatcher(None, x, y).ratio() >= 0.75
        return alike[x, y]

    best = [[0] * (m + 1) for _ in range(n + 1)]
    hit = [[False] * m for _ in range(n)]
    for i in range(n - 1, -1, -1):
        row, below = best[i], best[i + 1]
        for j in range(m - 1, -1, -1):
            hit[i][j] = same(i, j)
            row[j] = max(below[j], row[j + 1], below[j + 1] + 1 if hit[i][j] else 0)
    pairs, i, j = [], 0, 0
    while i < n and j < m:
        if hit[i][j] and best[i][j] == best[i + 1][j + 1] + 1:
            pairs.append((i, j))
            i, j = i + 1, j + 1
        elif best[i + 1][j] >= best[i][j + 1]:
            i += 1
        else:
            j += 1
    return pairs


def estimate(lines: list, heard: list) -> tuple[float, int, int] | None:
    """(shift, lines agreeing, lines matched) from heard [(t, word)] on the lyrics' clock;
    + means the singing comes later than the lines say. Only lines near the heard
    stretch take part, which keeps the matching small."""
    if not heard:
        return None
    lo, hi = heard[0][0] - SPAN, heard[-1][0] + SPAN
    ends = [t for t, _ in lines[1:]] + [lines[-1][0] + 10]
    ref, first = [], {}  # (line, word); the index of each line's first word
    for li, (t, text) in enumerate(lines):
        if lo <= t <= hi:
            for w in text.split():
                first.setdefault(li, len(ref))
                ref.append((li, w))
    if not ref:
        return None
    shift, gaps = 0.0, []
    for window in (SPAN, NEAR):
        spans = [(lines[li][0] + shift - window, ends[li] + shift + window) for li, _ in ref]
        pairs = match([w for _, w in ref], spans, heard)
        gaps = [heard[j][0] - lines[ref[i][0]][0] for i, j in pairs if first[ref[i][0]] == i]
        if not gaps:
            return None
        gaps.sort()
        shift = gaps[len(gaps) // 2]
    return shift, sum(abs(g - shift) <= AGREE for g in gaps), len(gaps)


# ── recording and the model ──

def default_output() -> str | None:
    """The node name of the default output (pw-record's own default is a microphone)."""
    try:
        out = subprocess.run(["wpctl", "inspect", "@DEFAULT_AUDIO_SINK@"], capture_output=True,
                             text=True, timeout=2).stdout
    except (OSError, subprocess.SubprocessError):
        return None
    for line in out.splitlines():
        if "node.name" in line and "=" in line:
            return line.split("=", 1)[1].strip().strip('"')
    return None


class Recorder:
    """The default output, 16 kHz mono, handed to on_chunk(audio bytes, stamps) on the
    GTK thread every CHUNK s and when stopped. stamps: (samples so far in this chunk,
    time.monotonic() when they had arrived), to tell when each sample played."""

    def __init__(self, on_chunk):
        self.on_chunk = on_chunk
        self.proc = None
        self.stopped = False
        threading.Thread(target=self.read, daemon=True).start()  # wpctl and all off the GTK thread

    def read(self):
        argv = ["pw-record", "--raw", "--rate", str(RATE), "--channels", "1", "--format", "f32",
                "-P", '{ stream.capture.sink = true node.name = mars-media-hear media.name = "Lyrics sync" }', "-"]
        if target := default_output():
            argv[1:1] = ["--target", target]
        try:
            self.proc = subprocess.Popen(argv, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                         stderr=subprocess.DEVNULL)
        except OSError as e:
            log(f"lyrics sync: {e}")
            return
        if self.stopped:  # stopped while starting
            self.proc.terminate()
        buf, stamps = bytearray(), []
        while data := self.proc.stdout.read(RATE // 10 * 4):
            buf += data
            stamps.append((len(buf) // 4, time.monotonic()))
            if len(buf) >= CHUNK * RATE * 4:
                GLib.idle_add(self.on_chunk, bytes(buf[: len(buf) // 4 * 4]), stamps)
                buf, stamps = bytearray(), []
        if len(buf) >= RATE * 4:  # stopped: a second or more is worth hearing
            GLib.idle_add(self.on_chunk, bytes(buf[: len(buf) // 4 * 4]), stamps)

    def stop(self):
        self.stopped = True
        if self.proc and self.proc.poll() is None:
            self.proc.terminate()


class Hearer:
    """Asks the dictation daemon what was sung: "hear ID PATH" datagrams to its socket,
    answered to ours. on_words(context, words) on the GTK thread for each answer;
    on_gone(self) if the daemon isn't there or stops answering."""

    def __init__(self, on_words, on_gone):
        self.on_words, self.on_gone = on_words, on_gone
        self.waiting = {}  # id -> (file, context, when asked)
        self.next = 0
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
        self.sock.bind(f"\0mars-media-hear-{id(self)}")  # abstract: nothing left on disk
        self.open = True
        threading.Thread(target=self.read, daemon=True).start()

    def ask(self, audio: bytes, context) -> None:
        self.next += 1
        rid = str(self.next)
        path = RUNTIME / f"mars-media-hear-{id(self)}-{rid}.f32"
        try:
            path.write_bytes(audio)
            self.sock.sendto(f"hear {rid} {path}".encode(), str(DAEMON))
            self.waiting[rid] = (path, context, time.monotonic())
        except OSError as e:  # no daemon (not installed, or stopped)
            path.unlink(missing_ok=True)
            log(f"lyrics sync: mars-dictate isn't answering ({e})")
            GLib.idle_add(self.gone)

    def read(self):
        self.sock.settimeout(5)
        while self.open:
            try:
                data = self.sock.recv(1 << 20)
            except TimeoutError:
                GLib.idle_add(self.check_late)
                continue
            except OSError:
                return
            try:
                answer = json.loads(data)
            except ValueError:
                continue
            GLib.idle_add(self.answered, answer)

    def answered(self, answer) -> bool:
        found = self.waiting.pop(str(answer.get("id")), None)
        if found:
            path, context, _ = found
            path.unlink(missing_ok=True)
            if "error" in answer:
                log(f"lyrics sync: {answer['error']}")
                self.gone()
            else:
                self.on_words(context, answer.get("words") or [])
        return GLib.SOURCE_REMOVE

    def check_late(self) -> bool:
        if any(time.monotonic() - asked > HEAR_TIMEOUT for _, _, asked in self.waiting.values()):
            log("lyrics sync: mars-dictate didn't answer")
            self.gone()
        return GLib.SOURCE_REMOVE

    def gone(self) -> bool:
        if self.open:
            self.close()
            self.on_gone(self)
        return GLib.SOURCE_REMOVE

    def busy(self) -> bool:
        return bool(self.waiting)

    def close(self) -> None:
        self.open = False
        for path, _, _ in self.waiting.values():
            path.unlink(missing_ok=True)
        self.waiting.clear()
        self.sock.close()


class AutoSync:
    """One song at a time: start() it, mark() where the song is a few times a second,
    pause() when the panel closes. on_shift(shift) once it's found."""

    def __init__(self, on_shift):
        self.on_shift = on_shift
        self.ok = available()
        self.sid = None
        self.lines, self.heard, self.marks = [], [], []
        self.recorder = self.hearer = None
        self.recorded = 0.0
        self.thinking = self.again = False  # matching on a thread; more heard since it began

    def start(self, key: str, lyrics: dict) -> None:
        """A song (or other lyrics for it) to sync, if not synced before."""
        self.stop()
        if not self.ok or not lyrics or "synced" not in lyrics or saved(key, lyrics) is not None:
            return
        self.sid = song_id(key, lyrics)
        self.lines = [(t, text) for t, text in lyrics["synced"] if text.strip()]

    def stop(self) -> None:
        """Done with this song: the found shift, a new song, or a shift set by hand."""
        self.sid = None
        self.heard, self.marks, self.recorded = [], [], 0.0
        self.pause()
        if self.hearer:
            self.hearer.close()
            self.hearer = None

    def pause(self) -> None:
        """Not following the song any more (the panel closed): stop recording. The model
        answers what it has, then goes (done())."""
        if self.recorder:
            self.recorder.stop()
            self.recorder = None

    def done(self) -> None:
        """Close the model when nothing is being recorded for it or waiting on it."""
        if self.hearer and not self.recorder and not self.hearer.busy():
            self.hearer.close()
            self.hearer = None

    def mark(self, now: float, t: float, running: bool) -> None:
        """Where the song is (t, on the lyrics' own clock, before any shift) at time.monotonic()
        now, and whether it's playing: records while it plays."""
        if not self.sid:
            return
        self.marks.append((now, t, running))
        if running and not self.recorder:
            self.recorder = Recorder(self.heard_chunk)
        elif not running and self.recorder:
            self.recorder.stop()
            self.recorder = None

    def heard_chunk(self, audio: bytes, stamps: list) -> bool:
        if self.sid:
            self.recorded += len(audio) / 4 / RATE
            if not self.hearer:
                try:
                    self.hearer = Hearer(self.got_words, self.hearer_gone)
                except OSError as e:
                    log(f"lyrics sync: {e}")
                    self.ok = False
                    self.stop()
                    return GLib.SOURCE_REMOVE
            self.hearer.ask(audio, (self.sid, stamps))
        return GLib.SOURCE_REMOVE

    def hearer_gone(self, hearer) -> None:
        """No answers from the daemon: leave this song be (the next one asks again)."""
        if hearer is self.hearer:
            self.hearer = None
            self.stop()

    def song_time(self, at: float) -> float | None:
        """The song's time when time.monotonic() was `at`, if it was playing on steadily
        then (not paused, not in a seek)."""
        marks = self.marks
        for (m0, t0, r0), (m1, t1, r1) in zip(marks, marks[1:]):
            if m0 <= at <= m1:
                steady = r0 and r1 and abs((t1 - t0) - (m1 - m0)) < 0.25
                return t0 + (at - m0) if steady else None
        if marks and marks[-1][2] and 0 <= at - marks[-1][0] < 0.6:
            return marks[-1][1] + (at - marks[-1][0])
        return None

    def got_words(self, context, words) -> None:
        sid, stamps = context
        if sid != self.sid:
            return
        for start, _end, word in words:
            sample = start * RATE
            at = next(((m - (n - sample) / RATE) for n, m in stamps if n >= sample), None)
            t = self.song_time(at) if at is not None else None
            if t is not None:
                self.heard.append((t, word))
        self.heard.sort()
        if self.marks:  # marks older than any audio still out aren't needed
            oldest = min((ctx[1][0][1] for _, ctx, _ in self.hearer.waiting.values()), default=time.monotonic()) \
                if self.hearer else time.monotonic()
            self.marks = [mk for mk in self.marks if mk[0] >= oldest - CHUNK - 5] or self.marks[-1:]
        if self.thinking:
            self.again = True
        else:
            self.think()
        self.done()

    def think(self) -> None:
        """estimate() on a thread: the matching takes a moment for a long song."""
        self.thinking, self.again = True, False
        sid, lines, heard = self.sid, list(self.lines), list(self.heard)

        def work():
            try:
                found = estimate(lines, heard)
            except (ValueError, IndexError) as e:
                log(f"lyrics sync: {e}")
                found = None
            GLib.idle_add(self.thought, sid, found)

        threading.Thread(target=work, daemon=True).start()

    def thought(self, sid, found) -> bool:
        self.thinking = False
        if sid == self.sid and found:
            shift, agree, matched = found
            if agree >= SETTLED and agree >= SHARE * matched:
                shift = round(shift, 2)
                save(sid, shift)
                self.stop()
                self.on_shift(shift)
                return GLib.SOURCE_REMOVE
        if sid == self.sid and self.again:
            self.think()
        elif sid == self.sid and self.recorded >= GIVE_UP:
            log("lyrics sync: the lines never agreed; left as they are")
            self.stop()
        return GLib.SOURCE_REMOVE
