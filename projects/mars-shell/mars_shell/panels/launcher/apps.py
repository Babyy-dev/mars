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

from .results import Result, best, text_score

USED_WEIGHT = 12   # score per doubling of an app's frecency...
USED_MAX = 25      # ...up to this much: a much-used app outranks a slightly better match
WINDOW_WEIGHT = 0.92  # a window ranks a little under an app matched as well
ACTION_WEIGHT = 0.9
GLYPH_WINDOW = "\uf2d0"  # a window, for one whose app has no icon


class Apps:
    def __init__(self):
        self.uses = Uses("launcher")
        self.apps: list[Gio.DesktopAppInfo] = []
        self.stale = True
        self.monitor = Gio.AppInfoMonitor.get()  # an entry installed or removed
        self.monitor.connect("changed", lambda *_: setattr(self, "stale", True))
        self.windows: list[dict] = []
        self.running: dict[str, dict] = {}
        self.by_class: dict[str, Gio.DesktopAppInfo] = {}

    def refresh(self) -> None:
        """On every open: the entries if they changed, and the windows open now."""
        if self.stale:
            self.stale = False
            self.apps = [a for a in Gio.AppInfo.get_all()
                         if isinstance(a, Gio.DesktopAppInfo) and a.should_show()]
            self.by_class = {}
            for a in self.apps:
                stem = (a.get_id() or "").removesuffix(".desktop").lower()
                self.by_class.setdefault(stem, a)
                self.by_class.setdefault(stem.rsplit(".", 1)[-1], a)  # org.gnome.Nautilus -> nautilus
                if wm := a.get_startup_wm_class():
                    self.by_class[wm.lower()] = a
        clients = hypr.query("clients") or []
        self.windows = [c for c in clients if c.get("mapped", True) and c.get("title")]
        self.windows.sort(key=lambda c: c.get("focusHistoryID", 99))
        # app id -> its window used last (the list is most recent first)
        self.running = {}
        for w in self.windows:
            app = self.app_of(w)
            if app is not None:
                self.running.setdefault(app.get_id(), w)

    def app_of(self, window: dict):
        return self.by_class.get((window.get("class") or window.get("initialClass") or "").lower())

    # ── results ──

    def results(self, words: list[str]) -> list[Result]:
        if not words:
            return self.suggestions()
        now = time.time()
        out = []
        for app in self.apps:
            fields = [(app.get_name() or "", 1.0), (app.get_generic_name() or "", 0.85),
                      (" ".join(app.get_keywords() or []), 0.85),
                      (os.path.basename(app.get_executable() or ""), 0.8),
                      ((app.get_id() or "").removesuffix(".desktop"), 0.75)]
            score = best(words, fields)
            used = self.used_bonus(app, now)
            if score is not None:  # (a tie goes to the shorter name: "k" finds kitty first)
                out.append(self.app_result(app, score + used - len(app.get_name() or "") / 100))
            # an action shows when the query names it: "firefox private", "private window"
            for action in app.list_actions():
                label = app.get_action_name(action) or ""
                if not any(text_score(w, label) for w in words):
                    continue
                s = best(words, [(label, 1.0), (app.get_name() or "", 0.9)])
                if s is not None:
                    out.append(self.action_result(app, action, label, s * ACTION_WEIGHT + used))
        for w in self.windows:
            app = self.app_of(w)
            name = app.get_name() if app else (w.get("class") or "")
            s = best(words, [(name, 1.0), (w["title"], 1.0)])  # (scattered letters: the name only)
            if s is not None:
                out.append(self.window_result(w, app, name, s * WINDOW_WEIGHT))
        return out

    def suggestions(self) -> list[Result]:
        by_id = {a.get_id(): a for a in self.apps}
        now = time.time()
        return [self.app_result(by_id[k], self.used_bonus(by_id[k], now), kind="Frequent")
                for k in self.uses.top(8) if k in by_id][:5]

    def used_bonus(self, app, now: float) -> float:
        used = self.uses.score(app.get_id(), now)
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
