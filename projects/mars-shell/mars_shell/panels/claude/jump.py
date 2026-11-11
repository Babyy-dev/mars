"""Going to a session: its VS Code window and the chat itself, or its terminal; whether
you're already looking at it; and the icon of where it runs. No GTK.

VS Code: its windows share one process, so the window is found by its title, which is
the project's folder name (window.title is "${rootName}", settings.json): the deepest
folder of the session's cwd that names a VS Code window. Once that window has focus, the
Claude extension's own link (vscode://anthropic.claude-code/open?session=ID) brings that
chat's tab forward; VS Code hands a link to the window that was focused last. Without
a matching window the link isn't sent, as it could open the chat a second time somewhere
else.

A terminal: the window whose process is one of the session's ancestors. A terminal
that keeps all its windows in one process (Ghostty) has them all match; then the one
whose title is the session's (Claude Code titles its terminal after the session) wins,
else the one used last."""

import os
from pathlib import Path
from urllib.parse import quote

from gi.repository import Gio

from mars_shell.shared import hypr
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
    if s.vscode and s.id:
        launch("code", "--open-url", LINK.format(quote(s.id)))
    return True


def in_view(s: Session, title: str = "") -> bool:
    """You're looking at it already (its window has focus), or at something fullscreen
    (a film, a game) that nothing should pop up over. Two socket requests, ~1 ms."""
    active = hypr.query("activewindow") or {}
    if not active.get("address"):
        return False
    if (active.get("fullscreen") or 0) & FULLSCREEN:
        return True
    window = window_of(s, title, hypr.query("clients") or [])
    return window is not None and window.get("address") == active["address"]


def window_of(s: Session, title: str, windows: list[dict]) -> dict | None:
    return vscode_window(s, windows) if s.vscode else terminal_window(s, title, windows)


def app_icon(s: Session):
    """Where it runs, as an icon: VS Code's (a GIcon), or a terminal's (a theme name)."""
    kind = "code" if s.vscode else "terminal"
    if kind not in _icons:
        if s.vscode:
            app = Gio.DesktopAppInfo.new("code.desktop")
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


def vscode_window(s: Session, windows: list[dict]) -> dict | None:
    code = [w for w in windows if (w.get("class") or "").lower() == "code"]
    for name in folders(s.cwd):
        for w in code:
            title = w.get("title") or ""
            # "${rootName}", or VS Code's default "file - folder - Visual Studio Code"
            if title == name or title.startswith(name + " [") or name in title.split(" - "):
                return w
    return code[0] if len(code) == 1 else None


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
    up = set(ancestors(s.pid))
    mine = [w for w in windows if w.get("pid") in up]
    if len(mine) > 1 and title:
        named = [w for w in mine if title in (w.get("title") or "")]
        if named:
            mine = named
    mine.sort(key=lambda w: w.get("focusHistoryID", 1 << 30))
    return mine[0] if mine else None
