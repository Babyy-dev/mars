"""The launcher's VS Code projects: every folder VS Code has opened, newest first. No GTK.

VS Code keeps a folder of state per project it has opened (workspaceStorage/<hash>/),
with a workspace.json naming the project; its state.vscdb changes whenever the project
is used. So the list is read from there: each workspace.json once (kept as just its
project's address), then the projects are built from those and their modification times
each time the launcher opens, and dropped when it closes. Nothing runs in between.

  stow, job rish       a project, by its folder's name (its parent folders count less)
  code, projects       the recent ones (code stow, vsc stow: the same as stow)

A project with its window open has the running dot: Enter goes to that window
(its window title starts with the project's name, settings.json), otherwise Enter opens it.
Shift+Enter opens a terminal in it."""

import json
import math
import os
import time
from pathlib import Path
from urllib.parse import unquote, urlparse

from mars_shell.shared.apps import VSCODE, find, vscode_title, vscode_windows
from mars_shell.shared.spawn import launch

from .apps import focus
from .results import Result, Text, best

STORAGE = Path(os.environ.get("XDG_CONFIG_HOME", Path.home() / ".config")) / "Code/User/workspaceStorage"
HOME = str(Path.home())
LISTING = {"code", "vscode", "vsc", "project", "projects"}  # "code" alone: the recent ones
LISTED = 5           # how many "code" lists
LIST_SCORE = 50      # under the VS Code app itself, which "code" also finds
MATCH_WEIGHT = 0.95  # a project ranks a little under an app matched as well
RECENT_MAX = 8       # score for one used just now, fading over...
RECENT_DAYS = 7      # ...about a week
GLYPH = "\U000F0A1E"  # a code file, if VS Code's icon is missing


class Project:
    __slots__ = ("uri", "name", "where", "remote", "path", "fields", "used")

    def __init__(self, uri: str):
        self.uri = uri
        u = urlparse(uri)
        path = unquote(u.path).rstrip("/")
        base = os.path.basename(path) or path
        self.remote = u.scheme != "file"
        if base.endswith(".code-workspace"):
            base = base.removesuffix(".code-workspace")
        if self.remote:
            host = remote_host(u.netloc)
            self.path = None
            # VS Code calls the window "<folder> [SSH: host]"
            self.name = base
            self.where = f"{host}:{path}"
            self.fields = [(Text(base), 1.0), (Text(path), 0.6), (Text(host), 0.6)]
        else:
            self.path = path
            self.name = base
            self.where = path.replace(HOME, "~", 1)
            self.fields = [(Text(base), 1.0), (Text(os.path.dirname(path)), 0.6)]
        self.used = 0.0


def remote_host(netloc: str) -> str:
    """ssh-remote+<hex of {"hostName", "user"}> or ssh-remote+alias -> user@host."""
    kind, _, rest = unquote(netloc).partition("+")
    try:
        d = json.loads(bytes.fromhex(rest))
        return f"{d['user']}@{d['hostName']}" if d.get("user") else d["hostName"]
    except (ValueError, KeyError, TypeError):
        return rest or kind


class Projects:
    def __init__(self):
        self.known: dict[str, str | None] = {}  # storage folder -> its project's uri (None: not one)
        self.projects: list[Project] = []
        self.open: dict[str, dict] = {}   # project uri -> its window
        self.claimed: set[str] = set()    # window rows a project row stands in for
        self.icon = None

    def refresh(self, windows: list[dict]) -> None:
        """On every open: each project's last use, and which have a window open."""
        if self.icon is None:
            app = find(*VSCODE)
            self.icon = app.get_icon() if app else False
        try:
            entries = list(os.scandir(STORAGE))
        except OSError:
            entries = []
        # a project can have more than one storage folder: it was used when the newest was
        used: dict[str, float] = {}
        for e in entries:
            if e.name not in self.known:
                self.known[e.name] = read_uri(Path(e.path))
            uri = self.known[e.name]
            if uri is None:
                continue
            try:
                t = os.stat(Path(e.path) / "state.vscdb").st_mtime
            except OSError:
                t = e.stat().st_mtime
            used[uri] = max(t, used.get(uri, 0.0))
        self.projects = []
        for uri, t in used.items():
            p = Project(uri)
            if p.path is not None and not os.path.isdir(p.path):
                continue  # deleted or moved
            p.used = t
            self.projects.append(p)
        self.projects.sort(key=lambda p: -p.used)
        # a window is a project's when its title starts with the project's name (window.title
        # is "${rootName}${separator}${activeEditorShort}"); two projects with one name: the
        # one used last
        self.open = {}
        self.claimed = set()
        for w in vscode_windows(windows):
            folder, _tab = vscode_title(w.get("title") or "")
            for p in self.projects:
                if p.uri not in self.open and folder == p.name:
                    self.open[p.uri] = w
                    self.claimed.add(f"window:{w['address']}")
                    break

    def drop(self) -> None:
        """When the launcher closes: only the storage folders' addresses stay."""
        self.projects = []
        self.open = {}
        self.claimed = set()

    def results(self, words: list[str]) -> list[Result]:
        if not words:
            return []
        rest = [w for w in words if w not in LISTING]
        now = time.time()
        if not rest:  # "code", "projects": the recent ones
            return [self.result(p, LIST_SCORE + self.recent(p, now))
                    for p in self.projects[:LISTED]]
        out = []
        for p in self.projects:
            s = best(rest, p.fields)
            if s is not None:
                out.append(self.result(p, s * MATCH_WEIGHT + self.recent(p, now)))
        return out

    @staticmethod
    def recent(p: Project, now: float) -> float:
        return RECENT_MAX * math.exp(-max(0.0, now - p.used) / (RECENT_DAYS * 86400))

    def result(self, p: Project, score: float) -> Result:
        window = self.open.get(p.uri)
        sub = f"{p.where} · {ago(p.used)}"
        terminal = {} if p.path is None else dict(alt=lambda: terminal_in(p.path), alt_hint="terminal")
        if window is not None:
            return Result(title=p.name, kind="Open", sub=p.where, score=score, running=True,
                          gicon=self.icon or None, glyph=GLYPH, run=lambda: focus(window),
                          key=f"project:{p.uri}", **terminal)
        return Result(title=p.name, kind="VS Code", sub=sub, score=score,
                      gicon=self.icon or None, glyph=GLYPH, run=lambda: open_project(p),
                      key=f"project:{p.uri}", **terminal)


def read_uri(folder: Path) -> str | None:
    try:
        d = json.loads((folder / "workspace.json").read_text())
    except (OSError, ValueError):
        return None
    uri = d.get("folder") or d.get("workspace")
    if not isinstance(uri, str) or uri.startswith("vscode-userdata:"):
        return None
    return uri


def open_project(p: Project) -> None:
    if p.remote:
        launch("code", "--folder-uri", p.uri, app=True)
    else:
        launch("code", p.path, app=True)


def terminal_in(path: str) -> None:
    launch(os.environ.get("TERMINAL", "ghostty"), f"--working-directory={path}", app=True)


def ago(t: float) -> str:
    """Used just now, 3 h ago, yesterday, 4 days ago, on 2 Nov."""
    secs = time.time() - t
    if secs < 3600:
        return "used just now" if secs < 120 else f"used {int(secs // 60)} min ago"
    if secs < 86400:
        return f"used {int(secs // 3600)} h ago"
    days = int(secs // 86400)
    if days == 1:
        return "used yesterday"
    if days < 7:
        return f"used {days} days ago"
    return "used on " + time.strftime("%-d %b", time.localtime(t))
