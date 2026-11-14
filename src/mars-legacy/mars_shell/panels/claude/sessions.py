"""The Claude Code sessions running on this machine, followed by events (no polling, no GTK).

Claude Code keeps a file per running session, ~/.claude/sessions/<pid>.json, and rewrites
it when the session's status changes:

  busy      working on a turn
  waiting   stopped for you: waitingFor says why ("permission prompt", or "input needed":
            a question for you, a dialog)
  idle      done, waiting for your next message

Claude Code's "waiting" is only a permission or a question, but a session that has
finished its turn needs you too, until you've looked: one counts as "unseen" from when it
goes idle until it's opened from the panel (or you reply, and it works again). What was
seen is kept as each session's status time, in $XDG_RUNTIME_DIR/mars-shell/claude-seen.json,
so a restarted host remembers it.

So the directory is watched (inotify), and each session's process is held by a pidfd,
which the kernel makes readable the moment the process exits: a crashed session, whose
file stays behind, goes from the list at once all the same. Nothing runs in between.

Titles aren't in that file: they're in the session's transcript (~/.claude/projects/
<cwd as a name>/<session id>.jsonl), which Claude Code appends to all the time. title()
reads only its tail, only when asked (the panel opening, a tooltip), and keeps what it
read until the file changes. The same tail says what a session is doing: the last step
it took this turn (a command, in Claude's own words for it; a file it edits), or what
it's asking. While the panel is open (track()), the transcripts of sessions at work are
watched too, so that line follows them.

Sessions on another machine (a VS Code window there over Remote-SSH, which runs Claude
Code there) come from remote.py, which reads the same files there and sends them here.

The format isn't a documented interface; if an update changes it, this finds no sessions
and the bar just doesn't show the icon (Claude Code's hooks would be the fallback)."""

import json
import os
import re
import time
from pathlib import Path

from gi.repository import Gio, GLib

from .remote import Remotes
from .steps import last_step
from .text import first_line

HOME = Path.home()
CONFIG = Path(os.environ.get("CLAUDE_CONFIG_DIR") or HOME / ".claude")
SESSIONS = CONFIG / "sessions"
PROJECTS = CONFIG / "projects"
TAIL = 256 * 1024   # bytes of a transcript read for its title (Claude rewrites the title
                    # line every few turns, so the last one is near the end)
SETTLE_MS = 40      # a burst of file events (write, rename, the .key file) reads once
SEEN = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}") / "mars-shell" / "claude-seen.json"
OLD_S = 30 * 60     # done this long before first being noticed (the host just started): seen
FOLLOW_MS = 400     # the activity line moves on at most this often

BUSY, WAITING, IDLE = "busy", "waiting", "idle"
RANK = {WAITING: 0, IDLE: 2, BUSY: 2}  # (an unseen finished one: 1; a seen idle one: 3)


class Session:
    __slots__ = ("pid", "id", "cwd", "started", "status", "waiting_for", "since", "entrypoint",
                 "name", "named", "proc_start", "unseen", "host")

    def __init__(self, d: dict, host: str = ""):
        self.host = host  # the machine it runs on over Remote-SSH, "" for this one
        self.pid = int(d["pid"])
        self.id = str(d.get("sessionId") or "")
        self.cwd = str(d.get("cwd") or "")
        self.started = (d.get("startedAt") or 0) / 1000
        self.status = d.get("status") if d.get("status") in RANK else IDLE
        self.waiting_for = d.get("waitingFor") or ""
        self.since = (d.get("statusUpdatedAt") or d.get("startedAt") or 0) / 1000
        self.entrypoint = str(d.get("entrypoint") or "")
        self.name = str(d.get("name") or "")
        self.named = d.get("nameSource") == "user"  # renamed by you (else derived: "stow-ee")
        self.proc_start = str(d.get("procStart") or "")
        self.unseen = False  # finished, and not looked at since (Sessions sets it)

    @property
    def vscode(self) -> bool:
        return self.entrypoint.startswith("claude-vscode")

    @property
    def project(self) -> str:
        return os.path.basename(self.cwd.rstrip("/")) or self.cwd or "~"

    @property
    def needs_you(self) -> bool:
        return self.status == WAITING or self.unseen

    @property
    def fresh(self) -> bool:
        """Opened and never sent anything (idle since it started)."""
        return self.status == IDLE and self.since - self.started < 2

    def key(self):
        """Asking you (the longest waiting first), then finished and unseen, then working,
        then the rest (the latest first in each)."""
        rank = 1 if self.unseen else (3 if self.status == IDLE else RANK[self.status])
        return (rank, self.since if rank == 0 else -self.since, self.pid)


class Sessions:
    """The one watcher, shared by the bar and the panel (Sessions.shared())."""

    _shared = None

    @classmethod
    def shared(cls) -> "Sessions":
        if cls._shared is None:
            cls._shared = cls()
        return cls._shared

    def __init__(self):
        self.list: list[Session] = []        # in order: what needs you first
        self.watchers = []
        self.asked = 0                        # times a session came to need you (Clawd hops)
        self.questions = 0                    # ... of them asking (a permission, a question: it waves)
        self.seen: dict[str, float] = load_seen()  # session id -> the status time you saw
        self.pidfds: dict[int, tuple[int, int]] = {}  # pid -> (fd, its GLib source)
        self.last: dict[str, str] = {}        # session id -> its status, as last read
        self.titles: dict[str, tuple] = {}    # session id -> ((size, mtime), title, prompt, doing)
        self.pending = 0
        self.stepping = 0
        self.monitor = None
        self.tracking = 0                     # how many want the activity followed (track())
        self.followed: dict[str, Gio.FileMonitor] = {}  # transcript path -> its monitor
        self.watch_dir()
        self.remote = Remotes(self.changed, self.remote_step)
        self.read()

    def watch(self, fn) -> None:
        """fn() after every change (coalesced, on the main loop)."""
        self.watchers.append(fn)

    # ── following ──

    def watch_dir(self) -> None:
        try:
            SESSIONS.mkdir(parents=True, exist_ok=True)  # (Claude Code never run yet)
        except OSError:
            pass
        self.monitor = Gio.File.new_for_path(str(SESSIONS)).monitor_directory(Gio.FileMonitorFlags.WATCH_MOVES, None)
        self.monitor.connect("changed", lambda *_: self.changed())

    def changed(self) -> None:
        if not self.pending:
            self.pending = GLib.timeout_add(SETTLE_MS, self.flush)

    def flush(self) -> bool:
        self.pending = 0
        if self.read():
            for fn in self.watchers:
                fn()
        return GLib.SOURCE_REMOVE

    def read(self) -> bool:
        """Read every session file again; True if anything shown changed."""
        found: dict[tuple[str, int], Session] = {}
        before = {(s.host, s.pid): s for s in self.list}
        try:
            entries = list(os.scandir(SESSIONS))
        except OSError:
            entries = []
        for e in entries:
            if not e.name.endswith(".json"):
                continue
            try:
                d = json.loads(Path(e.path).read_text())
                s = Session(d)
            except (OSError, ValueError, KeyError, TypeError):
                # caught mid-write: keep what it was
                pid = e.name.removesuffix(".json")
                if pid.isdigit() and ("", int(pid)) in before:
                    found["", int(pid)] = before["", int(pid)]
                continue
            if wanted(d) and alive(s):
                found["", s.pid] = s
        for host, pid, start, body in self.remote.sessions():
            try:
                d = json.loads(body)
                s = Session(d, host)
            except (ValueError, KeyError, TypeError):
                continue
            # its process runs there: the start time it was written with
            if wanted(d) and start and (not s.proc_start or s.proc_start == start):
                found[host, pid] = s
        now = time.time()
        for s in found.values():
            was = self.last.get(s.id)
            if was is None and s.id not in self.seen and s.status == IDLE and now - s.since > OLD_S:
                self.seen[s.id] = s.since  # long done when first noticed: not news
            s.unseen = s.status == IDLE and not s.fresh and self.seen.get(s.id) != s.since
            if was is not None and was != s.status and s.needs_you:
                self.asked += 1
                self.questions += s.status == WAITING
        self.last = {s.id: s.status for s in found.values()}
        self.hold([pid for host, pid in found if not host])
        new = sorted(found.values(), key=Session.key)
        same = [(s.host, s.pid, s.status, s.waiting_for, s.since, s.name, s.unseen) for s in new] == \
               [(s.host, s.pid, s.status, s.waiting_for, s.since, s.name, s.unseen) for s in self.list]
        self.list = new
        live = {s.id for s in new}
        for sid in [k for k in self.titles if k not in live]:
            del self.titles[sid]
        self.follow()
        return not same

    def track(self, on: bool) -> None:
        """Follow what the sessions at work are doing (their transcripts) while on: for
        whatever shows it (the panel), and only while it shows."""
        self.tracking = max(0, self.tracking + (1 if on else -1))
        self.follow()

    def follow(self) -> None:
        want = set()
        if self.tracking:
            for s in self.list:
                path = transcript(s) if s.status != IDLE and not s.host else None
                if path:
                    want.add(str(path))
        for path in [p for p in self.followed if p not in want]:
            self.followed.pop(path).cancel()
        for path in want - self.followed.keys():
            mon = Gio.File.new_for_path(path).monitor_file(Gio.FileMonitorFlags.NONE, None)
            mon.connect("changed", self.on_step)
            self.followed[path] = mon

    def on_step(self, *_a) -> None:
        if not self.stepping:  # a burst of appends: one look, FOLLOW_MS after the first
            self.stepping = GLib.timeout_add(FOLLOW_MS, self.stepped)

    def remote_step(self) -> None:
        """A remote session's transcript moved on: as on_step, while followed."""
        if self.tracking:
            self.on_step()

    def stepped(self) -> bool:
        self.stepping = 0
        for fn in self.watchers:
            fn()
        return GLib.SOURCE_REMOVE

    def hold(self, found: list[int]) -> None:
        """A pidfd per session's process here: readable when it exits."""
        for pid in [p for p in self.pidfds if p not in found]:
            fd, source = self.pidfds.pop(pid)
            GLib.source_remove(source)
            os.close(fd)
        for pid in found:
            if pid in self.pidfds:
                continue
            try:
                fd = os.pidfd_open(pid)
            except OSError:
                continue
            source = GLib.unix_fd_add_full(GLib.PRIORITY_DEFAULT, fd, GLib.IOCondition.IN, self.on_exit, pid)
            self.pidfds[pid] = (fd, source)

    def on_exit(self, _fd, _cond, pid) -> bool:
        fd, _source = self.pidfds.pop(pid, (None, None))
        if fd is not None:
            os.close(fd)
        self.changed()
        return GLib.SOURCE_REMOVE

    # ── what the bar and the panel ask ──

    def count(self, status: str, here: bool = False) -> int:
        """Sessions in this status (here: only those on this machine)."""
        return sum(1 for s in self.list if s.status == status and not (here and s.host))

    def needing(self) -> int:
        return sum(1 for s in self.list if s.needs_you)

    def mark_seen(self, *sessions: Session) -> None:
        """You've looked at these: a finished one no longer needs you."""
        changed = False
        for s in sessions:
            if s.status == IDLE and self.seen.get(s.id) != s.since:
                self.seen[s.id] = s.since
                changed = True
        if not changed:
            return
        live = {s.id for s in self.list}
        self.seen = {k: v for k, v in self.seen.items() if k in live}
        save_seen(self.seen)
        for s in self.list:
            s.unseen = s.status == IDLE and not s.fresh and self.seen.get(s.id) != s.since
        self.list.sort(key=Session.key)
        for fn in self.watchers:
            fn()

    def title(self, s: Session) -> tuple[str, str]:
        """(title, your last message) of a session: the name you gave it, else the one
        Claude gave it, else your last message, else its folder."""
        title, prompt, _doing = self.info(s)
        return title, prompt

    def doing(self, s: Session) -> str:
        """Its last step this turn ("Edit panel.py", "Run the tests"), or what it asks."""
        return self.info(s)[2] if s.status != IDLE else ""

    def info(self, s: Session) -> tuple[str, str, str]:
        if s.host:
            tail = self.remote.tail(s.host, s.id)  # (version, the lines that matter)
            stamp = ("remote", tail[0]) if tail else None
            read = lambda: parse_tail(tail[1]) if tail else {}  # noqa: E731
        else:
            path = transcript(s)
            try:
                st = path.stat() if path else None
            except OSError:
                st = None
            stamp = (st.st_size, st.st_mtime) if st else None
            read = lambda: read_tail(path) if st else {}  # noqa: E731
        cached = self.titles.get(s.id)
        if cached is None or cached[0] != stamp:
            found = read()
            cached = self.titles[s.id] = (stamp, found.get("title", ""), found.get("prompt", ""),
                                          found.get("doing", ""))
        _, title, prompt, doing = cached
        if s.named and s.name:
            title = s.name
        if not title:
            title = first_line(prompt) or ("New session" if s.fresh else s.project)
        return title, prompt, doing


def load_seen() -> dict:
    try:
        d = json.loads(SEEN.read_text())
        return {str(k): float(v) for k, v in d.items()} if isinstance(d, dict) else {}
    except (OSError, ValueError, TypeError):
        return {}


def save_seen(seen: dict) -> None:
    try:
        SEEN.parent.mkdir(parents=True, exist_ok=True)
        tmp = SEEN.with_suffix(".tmp")
        tmp.write_text(json.dumps(seen))
        tmp.replace(SEEN)
    except OSError:
        pass


def wanted(d: dict) -> bool:
    """Not a script's (claude -p, the SDK), nor one started ahead, unused."""
    return d.get("kind", "interactive") == "interactive" and not d.get("spare")


def alive(s: Session) -> bool:
    """Its process is still the one that wrote the file (a pid can be reused)."""
    try:
        stat = Path(f"/proc/{s.pid}/stat").read_text()
    except OSError:
        return False
    if not s.proc_start:
        return True
    fields = stat.rsplit(")", 1)[-1].split()
    return len(fields) > 19 and fields[19] == s.proc_start  # field 22, starttime


def transcript(s: Session) -> Path | None:
    if not s.id:
        return None
    path = PROJECTS / re.sub(r"[^A-Za-z0-9]", "-", s.cwd) / f"{s.id}.jsonl"
    if path.exists():
        return path
    return next(PROJECTS.glob(f"*/{s.id}.jsonl"), None)


MARKS = (b'"type":"custom-title"', b'"type":"ai-title"', b'"type":"last-prompt"')


def read_tail(path: Path) -> dict:
    """The last title (yours, else Claude's) and your last message, from the file's end."""
    try:
        with open(path, "rb") as f:
            f.seek(0, os.SEEK_END)
            size = f.tell()
            f.seek(max(0, size - TAIL))
            data = f.read()
    except OSError:
        return {}
    return parse_tail(data, cut=len(data) == TAIL)


def parse_tail(data: bytes, cut: bool = False) -> dict:
    """read_tail's reading of a transcript's end (cut: it starts mid-line); remote.py sends
    only the lines of it that matter."""
    out = {}
    lines = data.split(b"\n")
    if cut:
        lines = lines[1:]
    step = None  # the turn's last step: None while looking, "" once your message comes first
    for line in reversed(lines):
        if step is None and b'"isSidechain":true' not in line:
            if b'"type":"assistant"' in line and b'"tool_use"' in line:
                step = last_step(line)
            elif b'"type":"user"' in line and b'"tool_result"' not in line:
                step = ""  # your message, and no step since: it's thinking
        if not any(m in line for m in MARKS):
            continue
        try:
            d = json.loads(line)
        except ValueError:
            continue
        kind = d.get("type")
        if kind == "custom-title" and d.get("customTitle") and "custom" not in out:
            out["custom"] = d["customTitle"]
        elif kind == "ai-title" and d.get("aiTitle") and "ai" not in out:
            out["ai"] = d["aiTitle"]
        elif kind == "last-prompt" and d.get("lastPrompt") and "prompt" not in out:
            out["prompt"] = d["lastPrompt"]
        if len(out) == 3 and step is not None:
            break
    title = out.get("custom") or out.get("ai") or ""
    return {"title": title, "prompt": out.get("prompt", ""), "doing": step or ""}


def ago(since: float, now: float | None = None) -> str:
    """3 s, 4 min, 2 h, 3 days: how long a state has lasted."""
    secs = max(0, (now or time.time()) - since)
    if secs < 60:
        return "just now"
    if secs < 3600:
        return f"{int(secs // 60)} min"
    if secs < 86400:
        return f"{int(secs // 3600)} h"
    days = int(secs // 86400)
    return f"{days} day" + ("s" if days > 1 else "")


def state_text(s: Session, now: float | None = None, doing: str = "", timed: bool = True) -> str:
    """What it's doing and for how long, for a row's second line (timed=False: without
    the how long, for something that doesn't stay up to keep it moving)."""
    t = ago(s.since, now)
    if s.status == WAITING:
        if s.waiting_for == "permission prompt":
            what = f"wants to {doing[0].lower()}{doing[1:]}" if doing else "wants permission"
        else:
            what = f"asks: {doing}" if doing else "has a question"
        return f"{what} · {t}" if timed else what
    if s.status == BUSY:
        return f"{doing} · {t}" if doing else f"thinking · {t}"
    if s.fresh:
        return "new" if t == "just now" else f"opened {t} ago"
    if s.unseen:
        return "finished just now" if t == "just now" else f"finished {t} ago"
    return "done just now" if t == "just now" else f"done {t} ago"
