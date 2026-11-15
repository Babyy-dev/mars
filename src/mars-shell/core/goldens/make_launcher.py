#!/usr/bin/env python3
import importlib
import json
import os
import random
import sys
import tempfile
import time
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
SHELL = HERE.parents[2] / "mars-legacy"
TMP = Path(tempfile.mkdtemp())
NOW = 1_795_000_000.0
os.environ.update({
    "XDG_DATA_HOME": str(TMP / "data"), "XDG_DATA_DIRS": str(TMP / "data2"), "XDG_STATE_HOME": str(TMP / "state"),
    "XDG_CONFIG_HOME": str(TMP / "config"), "XDG_CACHE_HOME": str(TMP / "cache"), "HOME": "/usr", "LC_ALL": "C",
    "LANGUAGE": "", "TZ": "Europe/Berlin", "XDG_CURRENT_DESKTOP": "Hyprland",
    "PATH": f"{TMP / 'bin'}:/usr/bin",
})
time.tzset()
sys.path.insert(0, str(SHELL))
warnings.simplefilter("ignore")


def entry(name, exec_="true", **keys):
    lines = ["[Desktop Entry]", "Type=Application", f"Name={name}", f"Exec={exec_}"]
    actions = keys.pop("actions", {})
    for k, v in keys.items():
        lines.append(f"{k.replace('_', '-') if k.startswith('X_') else k}={v}")
    if actions:
        lines.append("Actions=" + ";".join(actions) + ";")
    for a, label in actions.items():
        lines += ["", f"[Desktop Action {a}]", f"Name={label}", "Exec=true"]
    return "\n".join(lines) + "\n"

APPS = {
    ("data2", "firefox.desktop"): entry("Firefox", "firefox %u", GenericName="Web Browser",
                                        Keywords="Internet;WWW;Browser;Web;Explorer;", Icon="firefox",
                                        actions={"new-window": "New Window", "new-private-window": "New Private Window"}),
    ("data2", "kitty.desktop"): entry("kitty", "kitty", GenericName="Terminal emulator", Icon="kitty", Keywords="term;shell;"),
    ("data2", "com.microsoft.VSCode.desktop"): entry("Visual Studio Code", "code %F", Icon="vscode",
                                                    GenericName="Text Editor", StartupWMClass="Code",
                                                    Keywords="vscode;", actions={"new-empty-window": "New Empty Window"}),
    ("data2", "org.gnome.Nautilus.desktop"): entry("Files", "nautilus --new-window %U", Icon="org.gnome.Nautilus",
                                                  Keywords="folder;manager;explore;disk;filesystem;"),
    ("data2", "libreoffice-writer.desktop"): entry("LibreOffice Writer", "libreoffice --writer %U",
                                                  GenericName="Word Processor", Icon="libreoffice-writer.png"),
    ("data2", "htop.desktop"): entry("Htop", "htop", Terminal="true", Icon="htop", GenericName="Process Viewer"),
    ("data2", "org.gnome.Calculator.desktop"): entry("Calculator", "gnome-calculator", Icon="accessories-calculator",
                                                    Keywords="calculation;arithmetic;scientific;financial;"),
    ("data2", "gimp.desktop"): entry("GNU Image Manipulation Program", "gimp-3.0 %U", GenericName="Image Editor",
                                    Icon="/usr/share/icons/gimp.svg", Keywords="GIMP;graphic;design;"),
    ("data2", "hidden-here.desktop"): entry("Hidden Here", "true", NoDisplay="true"),
    ("data2", "kde-only.desktop"): entry("Konsole", "konsole", OnlyShowIn="KDE;"),
    ("data2", "not-hypr.desktop"): entry("Not On Hyprland", "true", NotShowIn="Hyprland;"),
    ("data2", "shown-hypr.desktop"): entry("Only Hyprland Tool", "true", OnlyShowIn="Hyprland;GNOME;"),
    ("data2", "shadowed.desktop"): entry("Shadowed System Copy", "true"),
    ("data", "shadowed.desktop"): entry("Shadowed User Copy", "true", Icon="user-copy"),
    ("data2", "gone-user.desktop"): entry("Gone By User", "true"),
    ("data", "gone-user.desktop"): "[Desktop Entry]\nType=Application\nName=Gone By User\nExec=true\nHidden=true\n",
    ("data2", "kde/okular.desktop"): entry("Okular", "okular %U", GenericName="Document Viewer", Icon="okular"),
    ("data2", "link.desktop"): "[Desktop Entry]\nType=Link\nName=A Link\nURL=https://x\n",
    ("data2", "tryexec.desktop"): entry("Needs Program", "x", TryExec="surely-not-installed-xyz"),
    ("data2", "signal.desktop"): entry("Signal", "signal-desktop", Icon="signal-desktop", StartupWMClass="Signal"),
    ("data2", "spotify.desktop"): entry("Spotify", "spotify %U", Icon="spotify-client", GenericName="Music Player"),
    ("data2", "org.telegram.desktop.desktop"): entry("Telegram", "telegram-desktop", Icon="telegram"),
    ("data2", "thunderbird.desktop"): entry("Thunderbird", "thunderbird %u", GenericName="Mail Client",
                                           Keywords="Email;E-mail;Newsgroup;Feed;RSS", Icon="thunderbird",
                                           actions={"compose": "Write new message", "contacts": "Open address book"}),
    ("data2", "mpv.desktop"): entry("mpv Media Player", "mpv --player-operation-mode=pseudo-gui -- %U", Icon="mpv"),
    ("data2", "org.kde.krita.desktop"): entry("Krita", "krita %F", GenericName="Digital Painting", Icon="krita"),
    ("data2", "k.desktop"): entry("K", "k", Icon="k"),
    ("data2", "ka.desktop"): entry("Ka", "ka", Icon="k"),
    ("data2", "missing.desktop"): entry("Missing Program", "surely-missing-binary-xyz --flag"),
    ("data2", "quoted.desktop"): entry("Quoted Exec", "\"k a\" --x"),
    ("data2", "blender.desktop"): entry("Blender", "blender %f", GenericName="3D modeler", Icon="blender",
                                       Keywords="3d;cg;modeling;animation;painting;sculpting;texturing;video editing;"),
}
BINS = ["firefox", "kitty", "code", "nautilus", "libreoffice", "htop", "gnome-calculator", "gimp-3.0", "konsole",
        "signal-desktop", "spotify", "telegram-desktop", "thunderbird", "mpv", "krita", "k", "ka", "blender", "okular",
        "k a"]
(TMP / "bin").mkdir()
for b in BINS:
    (TMP / "bin" / b).write_text("#!/bin/sh\n")
    (TMP / "bin" / b).chmod(0o755)
for (d, rel), text in APPS.items():
    p = TMP / d / "applications" / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text)

FRECENCY = {"uses": {"firefox.desktop": [NOW - 100, NOW - 86400, NOW - 3 * 86400],
                     "kitty.desktop": [NOW - 5000] * 3, "com.microsoft.VSCode.desktop": [NOW - 60] * 12,
                     "org.gnome.Nautilus.desktop": [NOW - 30 * 86400], "gone.desktop": [NOW], "signal.desktop": [NOW - 7200]}}
(TMP / "state/mars").mkdir(parents=True)
(TMP / "state/mars/launcher.json").write_text(json.dumps(FRECENCY))
PENDING = [{"id": "a1", "due": NOW + 600, "kind": "timer", "label": "Tea", "length": 600, "set": NOW},
           {"id": "b2", "due": NOW + 2 * 86400 + 3600, "kind": "reminder", "label": "Dentist", "length": 0, "set": NOW},
           {"id": "c3", "due": NOW + 45, "kind": "timer", "label": "", "length": 300, "set": NOW - 255}]
CLIENTS = [
    {"address": "0xa", "class": "firefox", "title": "Mozilla Firefox — Inbox", "focusHistoryID": 2, "mapped": True,
     "workspace": {"id": 2, "name": "2"}},
    {"address": "0xb", "class": "kitty", "title": "~/stow: vim", "focusHistoryID": 1, "workspace": {"id": 3, "name": "3"}},
    {"address": "0xc", "class": "kitty", "title": "htop", "focusHistoryID": 4, "workspace": {"id": 3, "name": "3"}},
    {"address": "0xd", "class": "Code", "title": "doc · README.md", "focusHistoryID": 0, "workspace": {"id": 4, "name": "4"}},
    {"address": "0xe", "class": "SomeTool", "title": "Some Tool Window", "focusHistoryID": 5, "workspace": {"name": ""}},
    {"address": "0xf", "class": "firefox", "title": "Hidden", "mapped": False, "focusHistoryID": 6},
    {"address": "0x10", "class": "", "initialClass": "signal", "title": "Signal", "workspace": {"id": 5, "name": "5"}},
    {"address": "0x11", "class": "kitty", "title": "", "focusHistoryID": 7},
]
BINDS = [
    {"modmask": 64, "key": "Q", "keycode": 0, "description": "Close window", "has_description": True},
    {"modmask": 64, "key": "W", "keycode": 0, "description": "Close window", "has_description": True},
    {"modmask": 65, "key": "S", "keycode": 0, "description": "Take a screenshot of a region", "has_description": True},
    {"modmask": 0, "key": "Print", "keycode": 0, "description": "Screenshot", "has_description": True},
    {"modmask": 64, "key": "", "keycode": 10, "description": "Go to workspace 1", "has_description": True},
    {"modmask": 65, "key": "", "keycode": 11, "description": "Move window to workspace 2", "has_description": True},
    {"modmask": 64, "key": "F", "keycode": 0, "description": "Force full screen", "has_description": True},
    {"modmask": 0, "key": "XF86AudioMute", "keycode": 0, "description": "Mute", "has_description": True},
    {"modmask": 0, "key": "XF86AudioStop", "keycode": 0, "description": "Stop the music", "has_description": True},
    {"modmask": 64, "key": "left", "keycode": 0, "description": "Move focus left", "has_description": True},
    {"modmask": 64, "key": "H", "keycode": 0, "description": "Move focus left", "has_description": True},
    {"modmask": 12, "key": "Delete", "keycode": 0, "description": "Power menu", "has_description": True},
    {"modmask": 64, "key": "V", "keycode": 0, "description": "Clipboard history", "has_description": False},
    {"modmask": 64, "key": "mouse:272", "keycode": 0, "description": "Drag window", "has_description": True, "mouse": True},
    {"modmask": 64, "key": "R", "keycode": 0, "description": "Resize mode", "has_description": True, "submap": "resize"},
    {"modmask": 64, "key": "P", "keycode": 0, "description": "Pick a color", "has_description": True},
    {"modmask": 64, "key": "slash", "keycode": 0, "description": "Show the shortcuts", "has_description": True},
    {"modmask": 64, "key": "switch:on:Lid Switch", "keycode": 0, "description": "Lid", "has_description": True},
]
STORAGE = {
    "h1": ({"folder": "file:///usr/share/doc"}, 300),
    "h2": ({"folder": "file:///etc"}, 3 * 3600),
    "h3": ({"folder": "file:///usr/lib"}, 26 * 3600),
    "h4": ({"folder": "file:///usr/include"}, 4 * 86400),
    "h5": ({"folder": "file:///etc/systemd"}, 20 * 86400),
    "h6": ({"folder": "vscode-remote://ssh-remote%2B7b22686f73744e616d65223a22626f78222c2275736572223a22726f6f74227d/srv/app"}, 7200),
    "h7": ({"workspace": "file:///usr/stow.code-workspace"}, 60),
    "h8": ({"folder": "vscode-userdata:/settings"}, 60),
    "h9": (None, 60),
    "h10": ({"folder": "file:///nonexistent/gone"}, 60),
    "h11": ({"folder": "file:///usr/share/doc"}, 9 * 86400),
    "h12": ({"folder": "vscode-remote://ssh-remote%2Bmybox/home/me/site"}, 50 * 86400),
}
storage = TMP / "config/Code/User/workspaceStorage"
for folder, (ws, age) in STORAGE.items():
    d = storage / folder
    d.mkdir(parents=True)
    (d / "workspace.json").write_text(json.dumps(ws) if ws is not None else "{not json")
    db = d / "state.vscdb"
    db.write_text("")
    os.utime(db, (NOW - age, NOW - age))
(TMP / "state/mars/timers.json").write_text(json.dumps(PENDING))

time.time = lambda: NOW

hypr = importlib.import_module("mars_shell.shared.hypr")
hypr.query = lambda what: {"clients": CLIENTS, "binds": BINDS, "monitors": []}.get(what)
LAUNCHER = "mars_shell.panels.launcher"
calc, extras, lookup, panel, results, settings, shortcuts, things, timers, when = (
    importlib.import_module(f"{LAUNCHER}.{name}")
    for name in ("calc", "extras", "lookup", "panel", "results", "settings", "shortcuts", "things", "timers", "when"))
Apps = importlib.import_module(f"{LAUNCHER}.apps").Apps
Projects = importlib.import_module(f"{LAUNCHER}.projects").Projects

rng = random.Random(20261114)
out = [{"fn": "world", "in": {"apps": [[d, rel, t] for (d, rel), t in APPS.items()], "bins": BINS, "frecency": FRECENCY,
                              "pending": PENDING, "clients": CLIENTS, "binds": BINDS,
                              "storage": {k: [v[0], v[1]] for k, v in STORAGE.items()}, "now": NOW}, "out": None}]


def case(fn, inp, result):
    out.append({"fn": fn, "in": inp, "out": result})


def row(r):
    return [r.title, r.kind, r.sub, round(r.score, 9), r.key, r.glyph,
            r.gicon.to_string() if r.gicon is not None else None, r.swatch, r.running,
            r.alt_hint if r.alt else "", r.confirm, r.prose]


TEXTS = ["Firefox", "Visual Studio Code", "libreoffice writer", "LibreOffice-Writer", "org.gnome.Nautilus", "mpv Media Player",
         "kitty", "Ünïcode Name", "Straße", "ΣΑΣ", "a_b.c-d", "", "x"]
WORDS = ["f", "fi", "fire", "firefox", "frfx", "vsc", "vis", "code", "studio", "sc", "lw", "writer", "nau", "gn",
         "ünï", "straße", "σας", "b", "bc", "abcd", "ffx", "mpv", "mp", "pl", "x", "kty", "ity"]
for w in WORDS:
    for t in TEXTS:
        for loose in (True, False):
            case("text_score", [w, t, loose], results.text_score(w, t, loose))
for _ in range(300):
    ws = rng.sample(WORDS, rng.randint(1, 3))
    fields = [[t, rng.choice([1.0, 0.85, 0.6])] for t in rng.sample(TEXTS, rng.randint(1, 3))]
    loose = rng.random() < 0.7
    s = results.best(ws, [(t, w) for t, w in fields], loose=loose)
    case("best", [ws, fields, loose], s)

CALC = ["2^10", "2**10", "-2**2", "2**3**2", "15% of 80", "100 + 10%", "100 - 10%", "50%", "1/3", "2/3*3", "7 // 2",
        "-7 // 2", "7 % -3", "-7 % 3", "7.5 // 2", "-7.5 % 2", "0.1+0.2", "1e308*10", "10.0**400", "2**10001",
        "10**1000", "(10**1000)**1000", "2**-1", "0**-1", "0.0**-1", "1/0", "1//0", "1%0", "5.0%0", "sqrt(2)*3",
        "sqrt(-1)", "cbrt(-27)", "cbrt(8)", "sin(pi/2)", "cos(0)", "tan(pi/4)", "asin(2)", "ln(e)", "ln(8, 2)",
        "ln(8, 1)", "log(1000)", "log2(1024)", "log(0)", "exp(1)", "exp(1000)", "abs(-3)", "abs(-2.5)",
        "round(2.5)", "round(3.5)", "round(-0.5)", "round(2.675, 2)", "round(1234, -2)", "round(1250, -2)",
        "round(1234.5, -1)", "floor(-2.5)", "ceil(2.1)", "fact(10)", "fact(1001)", "fact(5.0)", "fact(-1)",
        "= 5", "=2", "== 3", "pi", "2*pi", "π*2", "tau/2", "e^2", "2 3", "2(3)", "(1,2)", "1<2", "1|2", "~1",
        "not 1", "True+1", "=True", "True*2", "None+1", "5km+3", "0x10 + 1", "0o17+1", "0b101+0", "1_000*2",
        "1__0+1", "01+1", "00+1", "1.5e3+1", ".5+.5", "5.+1", "1e+", "1j+1", "abs((-8)**(1/3))", "(-8)**(1/3)",
        "(-8)**0.5*0", "2**0.5", "10/4", "12345678901234567890*98765432109876543210", "9**9**2", "123456789*1000",
        "1234567.891*1", "0.0001234*1", "0.00001234*1", "1e15*1", "1e16*1", "2.0**53+1", "10**14*99", "-0.0*1",
        "3 × 4", "8 ÷ 2", "×3", "round(2.567, 2.0)", "round()", "sqrt()", "sqrt(4, 2)", "foo(2)", "sqrt(2)(3)",
        "2+", "(2+3", "2+3)", "((((1))))+1", "-(-(-(1)))+0", "--1+0", "+-+1-0", "1 if 1 else 2", "[1][0]+1",
        "abs(1+2j)", "5 % 3", "5%3", "50%+1", "(5)% 3", "10 of 5", "1 + 2%", "20% of 50%", "5 - - 5",
        "2^-2", "10^-400", "1/10**400", "10**400/10**399", "(10**400+1)/3", "2**64/3", "-2**64/3", "2**1023*2.0",
        "2**1024*1.0", "int(5)", "lambda: 1", "1.5.2+1", "1.e5+1", "0xg+1", "1e5j+1", "3!", "√4", "12 + 34 =",
        "fact(1000)//fact(999)", "fact(500)", "2**13300", "-2**13300", "7**5000", "100000000000000000000000000000*1",
        "1000000000000000000000000000000*1", "sin(1e300)", "ln(10**400)", "log(10**400)", "log2(2**2000)",
        "round(1e20)", "round(1.5e300)", "floor(1e300)", "1e300*1e10", "abs(-1e308*10)", "2.5//0.5", "-2.5//0.5",
        "1e-320/10", "round(0.5)", "round(1.5)", "round(-1.5)", "round(2.5, 0)", "round(0.125, 2)", "round(5, 1)"]
for t in CALC:
    case("calc", t, (lambda rs: [rs[0].title, calc.shown(calc.evaluate(t))[1]] if rs else None)(calc.results(t)))
NUMS = ["0", "1", "2", "3", "7", "10", "12", "100", "255", "1000", "1e3", "0.5", "1.5", "2.25", "3.14159", "1e-5",
        "99999999999", "123456789012345678", "0.1", "pi", "e", "tau", "True", "0x1f", "1_000"]
OPS = ["+", "-", "*", "/", "//", "%", "**", "^", " of ", "×", "÷"]
FUNCS = ["sqrt", "cbrt", "sin", "cos", "tan", "asin", "acos", "atan", "ln", "log", "log2", "exp", "abs", "round",
         "floor", "ceil", "fact"]


def expr(d=0):
    k = rng.random()
    if d > 3 or k < 0.35:
        n = rng.choice(NUMS)
        return n + ("%" if rng.random() < 0.08 else "")
    if k < 0.65:
        return f"{expr(d + 1)} {rng.choice(OPS)} {expr(d + 1)}"
    if k < 0.75:
        return f"-{expr(d + 1)}"
    if k < 0.88:
        return f"({expr(d + 1)})"
    f = rng.choice(FUNCS)
    args = ", ".join(expr(d + 1) for _ in range(1 if rng.random() < 0.85 else 2))
    return f"{f}({args})"


for _ in range(2500):
    t = expr()
    if rng.random() < 0.1:
        t = "=" + t
    res = calc.results(t)
    case("calc", t, [res[0].title, calc.shown(calc.evaluate(t))[1]] if res else None)

CONVERT = ["5 km to mi", "20 usd in inr", "$20 to eur", "100 f to c", "100f to c", "37 C to F", "300 k to c", "10 in to cm",
           "5 gb to mb", "3 kb in tb", "100 kmh to mph", "100 kph in m/s", "1 mile into km", "-40 c to f",
           "5 m to ft", "meet at 5 in room 2", "12 °F to °C", "1000 mb as gb", "1 h to +min", "5 kg to lb ", " 2 l to ml"]
for t in CONVERT:
    m = calc.CONVERT.search(t)
    case("convert", t, calc.qalc_query(t) if m else None)
LINES = ["3.106855961 mi", "= 1,664.5 INR", "≈ 18.54 EUR", "error: unknown unit", "5 km to mi", "", "3 mi + 188 yd",
         "2 mb·g", "≈ 37.77777778 °C", "1.82 × 10^3 m"]
calc.qalc_path = lambda: "/bin/true"
for t in CONVERT:
    for line in LINES:
        calc.qalc_line = lambda q, line=line: line
        rs = calc.slow(t)
        case("qalc", [t, line], rs[0].title if rs else None)

SPRING_GAP = [1_774_744_200.0, 1_774_747_800.0]
FALL_BACK = [1_792_884_600.0, 1_792_891_800.0]
NEW_YEARS_EVE = 1_798_758_000.0
BERLIN = [NOW, NOW + 13 * 3600, NOW + 22.5 * 3600, *SPRING_GAP, *FALL_BACK, NEW_YEARS_EVE]
PHRASES = ["tea 10m", "10 min tea", "timer 25", "timer 25 pasta", "in 1h30 stretch", "1 hour 30 min", "call judy at 5",
           "5pm call judy", "tomorrow 9am dentist", "friday 3pm", "remind me tomorrow morning to call mom",
           "remind me tonight", "alarm 7", "alarm in 10 min", "wake me up at 6:30", "timer 5pm", "at 17:30 standup",
           "at 09:00 gym", "at 0:30", "at 12 lunch", "12am", "at noon", "midnight snack", "half an hour", "an hour",
           "a quarter of an hour break", "half hour", "an m", "1.5h nap", "90s", "2 days", "in 10 min at 5",
           "tomorrow", "this evening at 8", "next friday at 3", "monday morning standup", "at 25", "at 7:61",
           "13pm", "at 5 a.m.", "at 5 am", "5 p", "at 5p", "remind me at 23:59", "timers", "reminder", "countdown 3",
           "tea, 10m!", "Remind me to CALL Mom at 6", "timer timer 5", "alarm alarm 7", "at by 5", "on monday at 9",
           "sunday 10", "tonight 9", "afternoon", "remind afternoon", "remind me this afternoon", "1d", "400 days",
           "0 min", "timer 0", "in for 5 min", "for 5 min", "after 2h", "at 7 tomorrow", "tmrw 7am", "tmr at 6",
           "today at 3", "wednesday at 1", "at 1:00pm", "1:00 pm", "at 11.30", "brightness 40", "5 m to ft",
           "the dentist at 9 and", "set a timer for 10 minutes", "10m10m", "1h30m"]
for now in BERLIN:
    for p in PHRASES:
        w = when.read(p, now)
        case("when", [p, now], None if w is None else {"due": w.due, "kind": w.kind, "label": w.label, "length": w.length, "asked": w.asked})
VOCAB = ["tea", "10", "min", "m", "5", "at", "pm", "am", "tomorrow", "friday", "timer", "remind", "me", "to", "call",
         "in", "1h30", "half", "an", "hour", "noon", "7:30", "17:00", "tonight", "morning", "alarm", "3", "the", "and"]
for _ in range(1500):
    p = " ".join(rng.choice(VOCAB) for _ in range(rng.randint(1, 6)))
    now = rng.choice(BERLIN)
    w = when.read(p, now)
    case("when", [p, now], None if w is None else {"due": w.due, "kind": w.kind, "label": w.label, "length": w.length, "asked": w.asked})
for s in [0, 0.4, 0.5, 1.5, 45, 59.5, 60, 61, 90, 599, 600, 601, 630, 3599, 3600, 3630, 5400, 86399, 86400, 90000,
          2 * 86400 + 3 * 3600, 172799.5] + [rng.uniform(0, 400000) for _ in range(200)]:
    case("length_text", s, when.length_text(s))
    case("left_text", s, when.left_text(s))
for now in BERLIN:
    for d in [60, 3600, 10 * 3600, 30 * 3600, 3 * 86400, 6.9 * 86400, 7 * 86400, 30 * 86400]:
        case("day_text", [now + d, now], when.day_text(now + d, now))

TIMER_QUERIES = ["tea 10m", "timer 25", "timers", "reminders alarms", "alarm", "call judy at 5", "5 m to ft",
                 "5 m to ft pasta sauce", "timer 5 m to ft", "timers please", "", "dentist tomorrow 9am"]
for pend in (True, False):
    (TMP / "state/mars/timers.json").write_text(json.dumps(PENDING if pend else []))
    for q in TIMER_QUERIES:
        for conv in (False, True):
            case("timers", [q, conv, pend], [row(r) for r in timers.results(q, converting=conv)])
(TMP / "state/mars/timers.json").write_text(json.dumps(PENDING))

EXTRA = ["?how to boil eggs", "?", "? ", ":sh ls -la", ":sh", ":sh ", "#88c0d0", "88c0d0", "#abc", "abc", "#ABCDEF",
         "#12345", "rgb(10, 20, 30)", "RGBA(300,0,0,0.5)", "rgb(1 2 3)", "rgb(0,0,0)", "rgb(255,255,255)",
         "rgb(128,128,128)", "#808080", "#ff8000", "right arrow", "arrow", "degree", "ar", "arr", "greek small letter alpha",
         "integral", "copyright", "nothing matches xyz", "", " ", "left right arrow", "black star", "sum", "n ary",
         "check mark", "euro", "infinity", "#000", "#fff", "hsl"]
for t in EXTRA:
    words = t.lower().split()
    for others in (0, 3):
        case("extras", [t, others], [row(r) for r in extras.results(t, words, others)])
for t in [":def word", ":def", ":de good morning", ":en>fr hello", ":zh-CN 你好", ":sh ls", ":def x", ":xx", ":de",
          ":de ", "de hi", ":en>de", ":abc>de hi", ":en-US>de hi", ":E>de hi"]:
    case("lookup", t, lookup.prefixed(t))



class Variant:
    def __init__(self, v):
        self.v = v

    def unpack(self):
        return self.v


class Proxy:
    def __init__(self, props):
        self.props_ = props

    def get_cached_property(self, name):
        return Variant(self.props_[name]) if name in self.props_ else None


class Obj:
    def __init__(self, path, ifaces):
        self.path, self.ifaces = path, ifaces

    def get_object_path(self):
        return self.path

    def get_interface(self, name):
        return self.ifaces.get(name)


class Manager:
    def __init__(self, objs):
        self.objs = objs

    def get_name_owner(self):
        return ":1.1"

    def get_objects(self):
        return self.objs

    def get_connection(self):
        return None


IWD = "net.connman.iwd"


def fake_world(st):
    """A host whose bar has the clients settings.py reads, from a fixture state."""
    bar = type("Bar", (), {})()
    if st.get("wifi") is not None:
        w = st["wifi"]
        objs = [Obj("/net/connman/iwd/0/3", {f"{IWD}.Device": Proxy({}), f"{IWD}.Station": Proxy({})})]
        for i, n in enumerate(w["networks"]):
            objs.append(Obj(f"/net/connman/iwd/0/3/{i}", {f"{IWD}.Network": Proxy(
                {"Name": n["name"], "Connected": n["connected"], "KnownNetwork": "/k" if n["known"] else None,
                 "Type": n["type"]})}))
        net = type("Net", (), {})()
        net.manager = Manager(objs)
        net.kind = w["kind"]
        net.name = w.get("name")
        net.first = lambda iface, objs=objs: next(((o.path, o.ifaces[iface]) for o in sorted(objs, key=lambda o: o.path) if iface in o.ifaces), (None, None))
        bar.network = net
    else:
        bar.network = None
    bt = type("Bt", (), {})()
    if st.get("bluetooth") is not None:
        b = st["bluetooth"]
        devices = [(d["path"], Proxy({k: v for k, v in {"Paired": d["paired"], "Connected": d["connected"], "Alias": d["name"],
                                                         "Icon": d["icon"]}.items() if v is not None}))
                   for d in b["devices"]]
        bz = type("Bz", (), {})()
        bz.running = lambda: True
        bz.objects = lambda iface, b=b, devices=devices: ([("/org/bluez/hci0", Proxy({"Powered": b["powered"]}))]
                                                         if iface.endswith("Adapter1") else devices)
        bt.bluez = bz
    else:
        bt.bluez = None
    bar.bluetooth = bt
    bar.vpn = type("V", (), {"state": st["vpn"]["state"] if st.get("vpn") else {}})()
    players = None
    if st.get("media") is not None:
        m = st["media"]
        player = type("P", (), {})()
        player.props = type("Props", (), {"playback_status": settings.PLAYING if m["playing"] else "Paused"})()
        players = type("Players", (), {})()
        players.current = lambda player=player: player
        players.track = lambda p, m=m: {"title": m["title"], "artist": m["artist"]}
    bar.players = players
    bar.inbox = type("I", (), {"recent": {svc: chats for svc, chats in st.get("chats", [])}})()
    host = type("Host", (), {})()
    host.panels = {"bar": bar}
    host.panel = lambda name: None
    return host


def apply_state(st):
    """The module-level sources settings.py reads, from the fixture."""
    s = st.get("sound")

    class FakeAudio:
        @staticmethod
        def shared():
            return FakeAudio()

        def level(self, kind):
            return (s["volume"], s["muted"]) if kind == "sink" else (0.5, s["mic_muted"])

        def default_id(self, kind):
            return s["default_sink"]

        def endpoints(self, kind):
            return [type("E", (), e)() for e in s["sinks"]]
    settings.Audio = FakeAudio
    settings.backlight = (lambda: "intel_backlight") if st.get("backlight") is not None else (lambda: None)
    settings.read_brightness = lambda dev: (st["backlight"], 100) if st.get("backlight") is not None else (0, 0)
    night = TMP / "night-off"
    night.unlink(missing_ok=True)
    if not st["night_light"]:
        night.write_text("")
    settings.NIGHT_OFF = str(night)
    v = st.get("vpn") or {}
    settings.target = lambda: v.get("target")
    settings.key_title = lambda k: v.get("target_title", "") if k else ""
    profs = [{"group": i} for i, _ in enumerate(v.get("groups", []))]
    settings.profiles = lambda: profs
    settings.locations = lambda ps: v.get("groups", [])
    p = st.get("power")
    settings.read = lambda path: p["current"]
    settings.profile_choices = lambda: p["choices"]
    settings.on_ac = lambda: p["on_ac"]
    settings.hotspot = type("H", (), {"state": staticmethod(lambda: {"state": "on" if st["hotspot"] else "off"})})
    settings.load_dnd = lambda: st["dnd"]


STATES = {
    "busy": {
        "wifi": {"kind": "connected", "name": "Home", "networks": [
            {"name": "Home", "connected": True, "known": True, "type": "psk"},
            {"name": "Cafe Free", "connected": False, "known": False, "type": "open"},
            {"name": "Neighbour", "connected": False, "known": False, "type": "psk"},
            {"name": "Office", "connected": False, "known": True, "type": "8021x"}]},
        "bluetooth": {"powered": True, "devices": [
            {"path": "/org/bluez/hci0/dev_1", "name": "AirPods Pro", "icon": "audio-headphones", "paired": True, "connected": False},
            {"path": "/org/bluez/hci0/dev_2", "name": "MX Keys", "icon": "input-keyboard", "paired": True, "connected": True},
            {"path": "/org/bluez/hci0/dev_3", "name": "Stranger", "icon": None, "paired": False, "connected": False},
            {"path": "/org/bluez/hci0/dev_4", "name": "Watch", "icon": "watch-thing", "paired": True, "connected": False}]},
        "sound": {"volume": 0.425, "muted": False, "mic_muted": True, "default_sink": "a", "sinks": [
            {"id": "a", "name": "alsa_output.pci", "label": "Speakers", "icon": "audio-speakers", "offered": True},
            {"id": "b", "name": "bluez_output.1", "label": "AirPods Pro", "icon": "audio-headphones", "offered": True},
            {"id": "c", "name": "hdmi", "label": "HDMI", "icon": "video-display", "offered": False}]},
        "backlight": 64, "night_light": True,
        "vpn": {"state": {"alt": "off"}, "target": "country/se", "target_title": "Sweden", "groups": [
            {"provider": "Mullvad", "countries": [
                {"key": "mullvad/se", "name": "Sweden", "cc": "se", "cities": [{"key": "mullvad/se/mma", "name": "Malmö"},
                                                                               {"key": "mullvad/se/sto", "name": "Stockholm"}]},
                {"key": "mullvad/de", "name": "Germany", "cc": "de", "cities": []}],
             "servers": [{"name": "my-box", "title": "My Box"}]}]},
        "power": {"current": "balanced", "choices": ["low-power", "quiet", "balanced", "performance"], "on_ac": True},
        "hotspot": False, "dnd": True,
        "media": {"title": "Song", "artist": "Artist", "playing": True},
        "chats": [["WhatsApp", [{"id": "1@s", "name": "Judy", "unread": 2}, {"id": "2@g", "name": "Family", "unread": 0}]]],
    },
    "quiet": {
        "wifi": {"kind": "off", "networks": []},
        "bluetooth": {"powered": False, "devices": []},
        "sound": {"volume": 1.0, "muted": True, "mic_muted": False, "default_sink": "a", "sinks": []},
        "backlight": None, "night_light": False,
        "vpn": {"state": {"alt": "connected", "tooltip": "Connected · Sweden\nexit 1.2.3.4"}, "target": None, "groups": []},
        "power": {"current": "performance", "choices": ["balanced", "performance"], "on_ac": False},
        "hotspot": True, "dnd": False, "media": {"title": "Quiet", "artist": "", "playing": False}, "chats": [],
    },
}
STATES["away"] = {
    "wifi": {"kind": "connecting", "networks": [
        {"name": "Home", "connected": True, "known": True, "type": "psk"},
        {"name": "Open Air", "connected": False, "known": False, "type": "open"}]},
    "bluetooth": {"powered": False, "devices": [
        {"path": "/org/bluez/hci0/dev_9", "name": "Buds", "icon": "audio-headset", "paired": True, "connected": False}]},
    "sound": {"volume": 0.0, "muted": False, "mic_muted": False, "default_sink": None, "sinks": [
        {"id": "b", "name": "bluez_output.9", "label": "Buds", "icon": "audio-headset", "offered": True}]},
    "backlight": None, "night_light": True,
    "vpn": {"state": {}, "target": "server/home", "target_title": "Home Box", "groups": []},
    "power": {"current": "", "choices": [], "on_ac": False},
    "hotspot": False, "dnd": False, "media": None, "chats": [],
}
out.append({"fn": "states", "in": STATES, "out": None})
THING_QUERIES = ["wifi", "wifi off", "turn off the wifi", "off wifi", "wifi on", "internet", "join cafe", "connect office",
                 "neighbour", "disconnect", "bluetooth", "bt off", "airpods", "connect airpods", "headphones", "keys",
                 "mute", "unmute", "volume", "volume 40", "vol 150", "40", "sound", "speakers", "airpods pro", "mic",
                 "microphone off", "brightness 30", "bright", "night light", "night light off", "vpn", "vpn sweden",
                 "connect vpn malmo", "stockholm", "vpn off", "germany", "my box", "dnd", "do not disturb off", "quiet",
                 "power mode", "low power", "performance", "hotspot", "hotspot on", "pause", "play", "next", "skip",
                 "music", "song", "restart", "shut down", "lock", "sleep", "hibernate", "log out", "message judy",
                 "judy", "family", "settings", "wifi settings", "battery", "inbox", "emoji", "power", "power menu",
                 "cancel tea", "timers", "tea", "dentist", "stop", "enable", "on", "off", "the", "please toggle my wifi",
                 "turn on bluetooth", "audio", "40%", "brightness 101", "dnd 5", "d", "w", "vpn 3"]
for name, st in STATES.items():
    apply_state(st)
    found = settings.Settings(fake_world(st)).things() + timers.things()
    for q in THING_QUERIES:
        case("things", [name, q], [row(r) for r in things.match(found, things.parse(q.lower().split()))])

apply_state(STATES["busy"])
apps = Apps()
apps.refresh()
projects = Projects()
projects.refresh([w for w, *_ in apps.windows])
panel.SHOWN = 10_000
recorded = []
fake = type("Fake", (), {})()
fake.apps, fake.projects, fake.slow_results = apps, projects, []
fake.things = settings.Settings(fake_world(STATES["busy"])).things() + timers.things()
fake.shortcuts = shortcuts.load()
fake.show_results = lambda found, keep: recorded.append(found)
RANK = ["", "f", "fi", "fir", "fire", "firef", "firefox", "frfx", "firefox private", "private window", "new window",
        "k", "ki", "kit", "kitty", "term", "terminal", "vsc", "vis", "code", "code doc", "doc", "etc", "systemd", "lib",
        "include", "projects", "app", "box", "site", "files", "nau", "folder", "writer", "lw", "word", "htop", "calc",
        "calculator", "2+2", "2^10", "15% of 80", "gimp", "image", "okular", "pdf", "signal", "spotify", "music",
        "telegram", "mail", "compose", "write", "mpv", "media", "krita", "paint", "blender", "3d", "ka", "x", "zz",
        "inbox", "vim", "htop window", "some tool", "tool", "close window", "screenshot", "how do i take a screenshot",
        "shortcuts", "keys", "mute key", "move focus left", "workspace 2", "full screen", "fullscreen", "picker",
        "pick color", "wifi", "wifi off", "airpods", "volume 40", "restart", "tea 10m", "timer 25", "timers",
        "call judy at 5", "5 km to mi", "100 c to f", "#88c0d0", "right arrow", "degree", "?search this",
        ":sh ls", ":def word", ":de hello", "nothing matches this at all", "dnd", "pause", "next", "sweden", "vpn",
        "message judy", "judy", "lock", "sleep", "power", "battery", "settings", "e", "o", "r", "s", "t"]
for _ in range(120):
    target = rng.choice(["firefox", "visual studio", "libreoffice", "thunderbird", "spotify", "telegram", "nautilus",
                         "blender", "krita", "screenshot", "wifi off", "volume 30", "tea 5m", "calculator", "signal"])
    RANK.append(target[: rng.randint(1, len(target))])
for q in RANK:
    fake.text = q
    recorded.clear()
    panel.LauncherPanel.update(fake)
    case("rank", q, [row(r) for r in recorded[-1]])


SESSION_VERBS = {("loginctl", "lock-session"): "session.lock", ("mars-sleep",): "session.sleep",
                 ("uwsm", "stop"): "session.logout", ("systemctl", "reboot"): "session.reboot",
                 ("systemctl", "poweroff"): "session.poweroff", ("systemctl", "hibernate"): "session.hibernate"}
REC = {"steps": [], "on_fail": None}
ACT_STATE = {}


def step(verb, args):
    REC["steps"].append({"do": verb, "args": args})


def rec_launch(*argv, app=False):
    if argv == ("mars-toggle-hyprsunset",):
        step("display.nightlight", {"on": not ACT_STATE["night_light"]})
    elif argv[:2] == ("mars-vpn", "down"):
        step("vpn.down", {})
    elif argv[:2] == ("mars-vpn", "up"):
        step("vpn.up", {"place": argv[2]} if len(argv) > 2 else {})
    elif argv[0] == "notify-send":
        REC["on_fail"] = {"app": argv[2], "summary": argv[3]}
    elif tuple(argv) in SESSION_VERBS:
        step(SESSION_VERBS[tuple(argv)], {})
    else:
        raise AssertionError(f"launch{argv}: not translated")
    return True


class RecConn:
    def call(self, bus, path, iface, method, params, *rest):
        if method == "Set":
            step("wifi.power", {"on": params.unpack()[2]})
        elif method == "Disconnect":
            step("wifi.disconnect", {})
        elif method == "Connect":
            step("wifi.join", {"network": path})
        else:
            raise AssertionError(method)


class RecPanel:
    def __init__(self, name):
        self.name = name

    def show(self):
        step("ui.open", {"panel": self.name, "args": []})

    def set_dnd(self, on):
        step("notify.dnd", {"on": on})


class SyncThread:
    def __init__(self, target, args=(), daemon=None):
        self.target, self.args = target, args

    def start(self):
        self.target(*self.args)


class GErr:
    message = "Boom"


def act_world(st):
    host = fake_world(st)
    bar = host.panels["bar"]
    if bar.network is not None:
        bar.network.manager.get_connection = lambda: RecConn()
    bz = bar.bluetooth.bluez
    if bz is not None:
        def bz_set(path, iface, name, value, cb):
            step("bluetooth.power", {"on": value.unpack()})
            cb(None, None)

        def bz_call(path, iface, method, done=None):
            step({"Disconnect": "bluetooth.disconnect", "Connect": "bluetooth.connect"}[method], {"device": path})
            if done:
                done(None, GErr())
        bz.set, bz.call = bz_set, bz_call
    host.panel = lambda name: RecPanel(name)
    host.dispatch = lambda words: step("ui.open", {"panel": words[1], "args": list(words[2:])})
    return host


def apply_act_state(st):
    apply_state(st)
    ACT_STATE.clear()
    ACT_STATE.update(st)
    s_ = st.get("sound")

    class RecAudio:
        @staticmethod
        def shared():
            return RecAudio()

        def level(self, kind):
            return (s_["volume"], s_["muted"]) if kind == "sink" else (0.5, s_["mic_muted"])

        def default_id(self, kind):
            return s_["default_sink"]

        def endpoints(self, kind):
            return [type("E", (), e)() for e in s_["sinks"]]

        def set_muted(self, kind, m):
            step("audio.set", {"kind": kind, "mute": m})

        def set_level(self, kind, v):
            step("audio.set", {"kind": kind, "volume": v})

        def set_default(self, kind, name):
            step("audio.default", {"kind": kind, "name": name})
    settings.Audio = RecAudio
    settings.osd_set_level = lambda name, v: step({"brightness": "display.brightness"}[name], {"set": v})
    settings.launch = rec_launch
    settings.set_profile = lambda p: step("power.mode", {"name": p})
    settings.hotspot.systemctl = staticmethod(lambda verb, done: step("hotspot.power", {"on": verb == "start"}))
    settings.control = lambda cmd: step("media.control", {"cmd": cmd})
    settings.threading = type("Th", (), {"Thread": SyncThread})
    timers.cancel = lambda tid: step("launcher.cancel_timer", {"id": tid})


def recorded_act(fn):
    REC["steps"], REC["on_fail"] = [], None
    if fn is not None:
        fn()
    return {"steps": list(REC["steps"]), **({"on_fail": REC["on_fail"]} if REC["on_fail"] else {})}


for name, st in STATES.items():
    apply_act_state(st)
    found = settings.Settings(act_world(st)).things() + timers.things()
    for t in found:
        case("act", [name, t.key or t.title, None], recorded_act(t.run))
        if t.set_level is not None:
            for n in (0, 40, 100):
                case("act", [name, t.key or t.title, n], recorded_act(lambda: t.set_level(n)))

target = HERE / "launcher.jsonl"
with open(target, "w", encoding="utf-8") as f:
    for c in out:
        f.write(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n")
print(f"{len(out) - 2} cases -> {target}", file=sys.stderr)
