"""The launcher's apps (desktop entries) and open windows (Hyprland's clients). No GTK.

Apps rank by how well the query matches and by how often and lately each was opened
(shared/frecency.py, ~/.local/state/mars/launcher.json); with nothing typed, the most
used are suggested. An app's own actions ("New Private Window") show when the query
names them. Apps start through uwsm-app, each in its own scope, as the old launcher
did; a terminal app opens in $TERMINAL."""

import math
import os
import time

from gi.repository import Gio, GLib

from mars_shell.shared import hypr
from mars_shell.shared.frecency import Uses
from mars_shell.shared.spawn import launch

from .results import Result, Text, best, text_score

USED_WEIGHT = 12   # score per doubling of an app's frecency...
USED_MAX = 25      # ...up to this much: a much-used app outranks a slightly better match
WINDOW_WEIGHT = 0.92  # a window ranks a little under an app matched as well
ACTION_WEIGHT = 0.9
GLYPH_WINDOW = "\uf2d0"  # a window, for one whose app has no icon


class Entry:
    """An app as the search sees it: what its desktop entry says (each field a GI call),
    read once when the entries are loaded rather than for every app on every keystroke."""

    __slots__ = ("app", "id", "name", "fields", "actions")

    def __init__(self, app: Gio.DesktopAppInfo):
        self.app = app
        self.id = app.get_id()
        self.name = app.get_name() or ""
        self.fields = [(Text(self.name), 1.0), (Text(app.get_generic_name() or ""), 0.85),
                       (Text(" ".join(app.get_keywords() or [])), 0.85),
                       (Text(os.path.basename(app.get_executable() or "")), 0.8),
                       (Text((self.id or "").removesuffix(".desktop")), 0.75)]
        # (action, its label, the label to match, the fields "firefox private" scores on)
        self.actions = []
        for action in app.list_actions():
            label = app.get_action_name(action) or ""
            self.actions.append((action, label, Text(label), [(Text(label), 1.0), (Text(self.name), 0.9)]))


class Apps:
    def __init__(self):
        self.uses = Uses("launcher")
        self.entries: list[Entry] = []
        self.by_id: dict[str, Entry] = {}
        self.stale = True
        self.monitor = Gio.AppInfoMonitor.get()  # an entry installed or removed
        self.monitor.connect("changed", lambda *_: setattr(self, "stale", True))
        self.windows: list[tuple] = []  # (window, its app or None, the name shown, fields for best())
        self.running: dict[str, dict] = {}
        self.by_class: dict[str, Gio.DesktopAppInfo] = {}

    def refresh(self) -> None:
        """On every open: the entries if they changed, and the windows open now."""
        if self.stale:
            self.stale = False
            self.entries = [Entry(a) for a in Gio.AppInfo.get_all()
                            if isinstance(a, Gio.DesktopAppInfo) and a.should_show()]
            self.by_id = {e.id: e for e in self.entries}
            self.by_class = {}
            for e in self.entries:
                stem = (e.id or "").removesuffix(".desktop").lower()
                self.by_class.setdefault(stem, e.app)
                self.by_class.setdefault(stem.rsplit(".", 1)[-1], e.app)  # org.gnome.Nautilus -> nautilus
                if wm := e.app.get_startup_wm_class():
                    self.by_class[wm.lower()] = e.app
        clients = hypr.query("clients") or []
        windows = [c for c in clients if c.get("mapped", True) and c.get("title")]
        windows.sort(key=lambda c: c.get("focusHistoryID", 99))
        # app id -> its window used last (the list is most recent first)
        self.running = {}
        self.windows = []
        for w in windows:
            app = self.app_of(w)
            if app is not None:
                self.running.setdefault(app.get_id(), w)
            name = app.get_name() if app else (w.get("class") or "")
            self.windows.append((w, app, name, [(Text(name), 1.0), (Text(w["title"]), 1.0)]))

    def app_of(self, window: dict):
        return self.by_class.get((window.get("class") or window.get("initialClass") or "").lower())

    # ── results ──

    def results(self, words: list[str]) -> list[Result]:
        if not words:
            return self.suggestions()
        now = time.time()
        out = []
        for e in self.entries:
            score = best(words, e.fields)
            used = None  # (frecency, worked out only for an app that matched)
            if score is not None:  # (a tie goes to the shorter name: "k" finds kitty first)
                used = self.used_bonus(e.id, now)
                out.append(self.app_result(e.app, score + used - len(e.name) / 100))
            # an action shows when the query names it: "firefox private", "private window"
            for action, label, text, fields in e.actions:
                if not any(text_score(w, text) for w in words):
                    continue
                s = best(words, fields)
                if s is not None:
                    if used is None:
                        used = self.used_bonus(e.id, now)
                    out.append(self.action_result(e.app, action, label, s * ACTION_WEIGHT + used))
        for w, app, name, fields in self.windows:
            s = best(words, fields)  # (scattered letters: the name only)
            if s is not None:
                out.append(self.window_result(w, app, name, s * WINDOW_WEIGHT))
        return out

    def suggestions(self) -> list[Result]:
        now = time.time()
        return [self.app_result(self.by_id[k].app, self.used_bonus(k, now), kind="Frequent")
                for k in self.uses.top(8) if k in self.by_id][:5]

    def used_bonus(self, app_id: str, now: float) -> float:
        used = self.uses.score(app_id, now)
        return min(USED_MAX, USED_WEIGHT * math.log2(1 + used)) if used else 0.0

    def app_result(self, app, score: float, kind: str = "Application") -> Result:
        window = self.running.get(app.get_id())
        if window is not None:  # Enter goes to its window; Shift+Enter opens another
            return Result(title=app.get_name(), kind="Running", score=score, gicon=app.get_icon(),
                          running=True, run=lambda: self.go_to(app, window),
                          alt=lambda: self.open(app), alt_hint="new window", key=f"app:{app.get_id()}")
        return Result(title=app.get_name(), kind=kind, score=score, gicon=app.get_icon(),
                      run=lambda: self.open(app),
                      key=f"app:{app.get_id()}")

    def action_result(self, app, action: str, label: str, score: float) -> Result:
        return Result(title=label, kind=app.get_name(), score=score, gicon=app.get_icon(),
                      run=lambda: self.open(app, action), key=f"action:{app.get_id()}:{action}")

    def window_result(self, w: dict, app, name: str, score: float) -> Result:
        ws = (w.get("workspace") or {}).get("name", "")
        return Result(title=w["title"], kind="Window", score=score,
                      gicon=app.get_icon() if app else None, glyph=GLYPH_WINDOW,
                      sub=f"{name} · workspace {ws}" if ws else name,
                      run=lambda: focus(w),
                      key=f"window:{w['address']}")

    # ── opening ──

    def go_to(self, app, window: dict) -> None:
        self.uses.record(app.get_id())
        focus(window)

    def open(self, app, action: str | None = None) -> None:
        self.uses.record(app.get_id())
        if app.get_boolean("Terminal") and not action:
            try:  # (GLib's parser: an Exec line's quoting is the shell's, "\\$" inside "")
                argv = [a for a in GLib.shell_parse_argv(app.get_commandline() or "")[1]
                        if not a.startswith("%")]
            except GLib.Error:
                argv = []
            if argv:
                launch(os.environ.get("TERMINAL", "ghostty"), "-e", *argv, app=True)
                return
        launch(f"{app.get_id()}:{action}" if action else app.get_id(), app=True)


def focus(window: dict) -> None:
    """Go to a window, on whatever workspace it is."""
    hypr.dispatch(f"hl.dsp.focus({{ window = 'address:{window['address']}' }})")
