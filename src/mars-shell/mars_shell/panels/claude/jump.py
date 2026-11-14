"""Going to a session: its VS Code window and the chat itself, or its terminal; whether
you're already looking at it; and the icon of where it runs. No GTK.

VS Code: its windows share one process, so the window is found by its title, the
project's folder and the active tab ("stow · Fix the login test", settings.json; a chat's
tab is its title, cut to 24 characters and "…" by the extension): the window showing the
chat, else the one used last of those on the session's folder (the deepest of its cwd's
folders that names one). A chat moved out to a window of its own is one of them, with
the same folder. You're looking at a chat when it's the focused window's active tab.

Once that window has focus, the Claude extension's own link (vscode://anthropic.claude-
code/open?session=ID) brings that chat's tab forward; VS Code hands a link to the window
that was focused last. Without a matching window the link isn't sent, as it could open
the chat a second time somewhere else. Nor after a VS Code update until VS Code restarts:
then the `code` that would carry it is a newer version than the one running, which it
doesn't find, so it starts a second VS Code (a new window) instead.

A terminal: the window whose process is one of the session's ancestors. A terminal
that keeps all its windows in one process (Ghostty) has them all match; then the one
whose title is the session's (Claude Code titles its terminal after the session) wins,
else the one used last.

A session on another machine (a VS Code window there over Remote-SSH: "crossfield [SSH:
devbox] · README.md") matches only that machine's windows, and one here only this
machine's. One in a terminal there isn't found: its process isn't here."""

import json
import os
from pathlib import Path
from urllib.parse import quote

from mars_shell.shared import hypr
from mars_shell.shared.apps import VSCODE, VSCODE_CLASSES, find, vscode_remote, vscode_title, vscode_windows
from mars_shell.shared.spawn import launch

from .sessions import Session

HOME = str(Path.home())
LINK = "vscode://anthropic.claude-code/open?session={}"
FULLSCREEN = 2  # Hyprland's fullscreen mode bit (1 is maximized)
ICON_TERMINAL = "utilities-terminal"
_icons: dict = {}


def jump(s: Session, title: str = "") -> bool:
    """Go to the session; False if its window wasn't found."""
    window = window_of(s, title, hypr.query("clients") or [])
    if window is None:
        return False
    hypr.dispatch(f"hl.dsp.focus({{ window = 'address:{window['address']}' }})")
    if s.vscode and s.id and link_reaches(window):
        launch("code", "--open-url", LINK.format(quote(s.id)))
    return True


LOOKING, FULLSCREEN_APP = "looking", "fullscreen"


def in_view(s: Session, title: str = "") -> str:
    """LOOKING: you're looking at it already (a VS Code chat: its tab is the focused
    window's active one; a terminal: its window has focus); FULLSCREEN_APP: at something
    fullscreen (a film, a game) that nothing should pop up over; else "". Two socket
    requests at most, ~1 ms."""
    active = hypr.query("activewindow") or {}
    if not active.get("address"):
        return ""
    if (active.get("fullscreen") or 0) & FULLSCREEN:
        return FULLSCREEN_APP
    if s.vscode:
        if (active.get("class") or "").lower() not in VSCODE_CLASSES:
            return ""
        folder, tab = vscode_title(active.get("title") or "")
        here = vscode_remote(active.get("title") or "") == s.host
        return LOOKING if here and folder in folders(s.cwd) and same_tab(tab, title) else ""
    window = terminal_window(s, title, hypr.query("clients") or [])
    return LOOKING if window is not None and window.get("address") == active["address"] else ""


def window_of(s: Session, title: str, windows: list[dict]) -> dict | None:
    return vscode_window(s, title, windows) if s.vscode else terminal_window(s, title, windows)


def app_icon(s: Session):
    """Where it runs, as an icon: VS Code's (a GIcon), or a terminal's (a theme name)."""
    kind = "code" if s.vscode else "terminal"
    if kind not in _icons:
        if s.vscode:
            app = find(*VSCODE)
            _icons[kind] = (app.get_icon() if app else None) or "com.visualstudio.code"
        else:
            _icons[kind] = ICON_TERMINAL
    return _icons[kind]


def folders(cwd: str) -> list[str]:
    """The cwd's folder names, deepest first, stopping above home."""
    out = []
    path = cwd.rstrip("/")
    while path and path not in ("/", HOME):
        out.append(os.path.basename(path))
        path = os.path.dirname(path)
    return out


def vscode_window(s: Session, title: str, windows: list[dict]) -> dict | None:
    code = [w for w in vscode_windows(windows) if vscode_remote(w.get("title") or "") == s.host]
    names = folders(s.cwd)
    ours = []  # (how deep its folder is in the cwd, how long since it had focus, window)
    for w in code:
        folder, tab = vscode_title(w.get("title") or "")
        if folder not in names:
            continue
        if same_tab(tab, title):
            return w  # it's showing the chat
        ours.append((names.index(folder), w.get("focusHistoryID", 1 << 30), w))
    if ours:
        return min(ours, key=lambda o: o[:2])[2]
    return code[0] if len(code) == 1 else None


def same_tab(tab: str, title: str) -> bool:
    """Whether a VS Code tab is this chat's: its title, or its start and "…" (the extension
    cuts a chat's tab at 24 characters)."""
    tab, title = " ".join(tab.split()), " ".join(title.split())
    if not tab or not title:
        return False
    if tab.endswith("…"):
        return len(tab) > 1 and title.startswith(tab[:-1])
    return tab == title


def link_reaches(window: dict) -> bool:
    """Whether `code --open-url` would hand the link to this running VS Code: the CLI looks
    for the running one's socket, named after the version's start (vscode-<hash>-1.14-main
    .sock), and the CLI is the installed version (product.json beside the binary, which an
    update replaces under the running one). Can't tell: yes, as before."""
    try:
        exe = os.readlink(f"/proc/{window['pid']}/exe").removesuffix(" (deleted)")
        version = json.loads((Path(exe).parent / "resources/app/product.json").read_text())["version"]
    except (OSError, ValueError, KeyError, TypeError):
        return True
    run = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}")
    return any(run.glob(f"vscode-*-{version[:4]}-main.sock"))


def ancestors(pid: int) -> list[int]:
    out = []
    while pid > 1 and len(out) < 32:
        out.append(pid)
        try:
            stat = Path(f"/proc/{pid}/stat").read_text()
            pid = int(stat.rsplit(")", 1)[-1].split()[1])
        except (OSError, ValueError, IndexError):
            break
    return out


def terminal_window(s: Session, title: str, windows: list[dict]) -> dict | None:
    if s.host:
        return None  # its pid is the other machine's
    up = set(ancestors(s.pid))
    mine = [w for w in windows if w.get("pid") in up]
    if len(mine) > 1 and title:
        named = [w for w in mine if title in (w.get("title") or "")]
        if named:
            mine = named
    mine.sort(key=lambda w: w.get("focusHistoryID", 1 << 30))
    return mine[0] if mine else None
