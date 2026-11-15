#!/usr/bin/env python3
import ast
import importlib
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHELL = HERE.parents[2] / "mars-legacy"
sys.path.insert(0, str(SHELL))

spawn = importlib.import_module("mars_shell.shared.spawn")
SETTINGS = importlib.import_module("mars_shell.panels.sound.look").SETTINGS
projects = importlib.import_module("mars_shell.panels.launcher.projects")

GOOGLE_SETTINGS = next(
    ast.literal_eval(n.value) for n in ast.parse((SHELL / "mars_shell/panels/calendar/panel.py").read_text()).body
    if isinstance(n, ast.Assign) and getattr(n.targets[0], "id", "") == "GOOGLE_SETTINGS")

OUT = []


def host_env_removed() -> list[str]:
    """The variables host.main() pops from os.environ (so no app it starts gets them)."""
    tree = ast.parse((SHELL / "mars_shell/host.py").read_text())
    main = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == "main")
    out = []
    for n in ast.walk(main):
        if (isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and n.func.attr == "pop"
                and ast.unparse(n.func.value) == "os.environ"):
            out.append(ast.literal_eval(n.args[0]))
    return out


def record(call, uwsm: bool, terminal: str | None):
    seen = []

    class Popen:
        def __init__(self, argv, **kw):
            seen.append({"argv": list(argv), "start_new_session": kw.get("start_new_session", False),
                         "stdin": kw.get("stdin") == subprocess.DEVNULL, "stdout": kw.get("stdout") == subprocess.DEVNULL,
                         "stderr": kw.get("stderr") == subprocess.DEVNULL, "env": "env" in kw, "cwd": kw.get("cwd")})

    spawn.subprocess.Popen = Popen
    projects.launch = spawn.launch
    spawn.shutil.which = lambda name: "/usr/bin/uwsm-app" if uwsm and name == "uwsm-app" else None
    if terminal is None:
        os.environ.pop("TERMINAL", None)
    else:
        os.environ["TERMINAL"] = terminal
    ok = call()
    assert len(seen) == 1, seen
    return {"ok": ok, **seen[0]}


def case(name, ui, call, terminal=None):
    for uwsm in (True, False):
        OUT.append({"case": "launch", "name": name, "uwsm": uwsm, "terminal": terminal, "ui": ui,
                    "py": record(call, uwsm, terminal)})


def main():
    def term():
        return os.environ.get("TERMINAL", "ghostty")

    case("sound settings", {"do": "spawn.cmd", "args": {"argv": ["pavucontrol"], "app": True}},
         lambda: spawn.launch(*SETTINGS, app=True))
    case("google calendar settings", {"do": "spawn.cmd", "args": {"argv": ["xdg-open", GOOGLE_SETTINGS], "app": True}},
         lambda: spawn.launch("xdg-open", GOOGLE_SETTINGS, app=True))
    case("google calendar settings (spawn.open)", {"do": "spawn.open", "args": {"uri": GOOGLE_SETTINGS}},
         lambda: spawn.launch("xdg-open", GOOGLE_SETTINGS, app=True))
    for t in (None, "kitty", "foot --app-id x"):
        case("bar cpu: btop", {"do": "spawn.cmd", "args": {"argv": ["btop"], "terminal": True}},
             lambda: spawn.launch(term(), "-e", "btop", app=True), terminal=t)
    for t in (None, "kitty"):
        case("launcher: a project's folder in a terminal",
             {"do": "spawn.cmd", "args": {"argv": [], "terminal": True, "folder": "/usr/src/my project"}},
             lambda: projects.terminal_in("/usr/src/my project"), terminal=t)
    case("a link", {"do": "spawn.cmd", "args": {"argv": ["xdg-open", "https://example.org/a?b=c&d"], "app": True}},
         lambda: spawn.launch("xdg-open", "https://example.org/a?b=c&d", app=True))
    case("an app", {"do": "spawn.app", "args": {"desktop_id": "firefox.desktop"}},
         lambda: spawn.launch("firefox.desktop", app=True))
    case("an app's action", {"do": "spawn.app", "args": {"desktop_id": "firefox.desktop", "action": "new-window"}},
         lambda: spawn.launch("firefox.desktop:new-window", app=True))
    case("not an app", {"do": "spawn.cmd", "args": {"argv": ["mars-vpn", "toggle"]}},
         lambda: spawn.launch("mars-vpn", "toggle"))
    OUT.append({"case": "host env", "removed": host_env_removed()})
    path = HERE / "spawn.jsonl"
    with open(path, "w") as f:
        for c in OUT:
            f.write(json.dumps(c, ensure_ascii=False) + "\n")
    print(f"{len(OUT)} cases -> {path}")


if __name__ == "__main__":
    main()
