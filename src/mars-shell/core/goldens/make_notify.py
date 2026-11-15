#!/usr/bin/env python3
"""Goldens for the notify module's pure parts, from today's Python (INTERFACE.md 7.1).

    python3 -I goldens/make_notify.py      (from core/; writes goldens/notify.jsonl)

  parse     model.parse() of a Notify call (app name and icon from desktop entries, actions,
            urgency, timeout, transient/resident, the VIA split, the picture's source, the code)
  sync      server.Server.sync_key() of the hints
  code      model.one_time_code()
  markup    card.markup(): the body as the card shows it (Pango decides what is valid)

The desktop entries parse() looks up are fake ones, written to a temp dir that is the only
XDG data dir while this runs; the first line of the output carries them, and the Rust test
builds the same dir. The language is pinned (LC_ALL=de_DE.UTF-8) for the Name[de] lookup.
"""

import json
import os
import random
import sys
import tempfile
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

APPS = {
    "fakeapp.desktop": "[Desktop Entry]\nType=Application\nName=Fake App\nName[de]=Falsche App\nIcon=fake-icon\nExec=true\n",
    "full.desktop": "[Desktop Entry]\nType=Application\nName=Short\nX-GNOME-FullName=Full Name\nIcon=/usr/share/pixmaps/full.png\nExec=true\n",
    "hidden.desktop": "[Desktop Entry]\nType=Application\nName=Hidden\nHidden=true\nExec=true\n",
    "tryexec.desktop": "[Desktop Entry]\nType=Application\nName=Needs A Program\nTryExec=surely-not-installed-xyz\nExec=x\n",
    "sub/dir.desktop": "[Desktop Entry]\nType=Application\nName=In A Folder\nIcon=folder-app\nExec=true\n",
    "lower.desktop": "[Desktop Entry]\nType=Application\nName=Lower Case\nExec=true\n",
    "noicon.desktop": "[Desktop Entry]\nType=Application\nName=No Icon\nExec=true\n",
    "link.desktop": "[Desktop Entry]\nType=Link\nName=A Link\nURL=https://x\n",
}
tmp = tempfile.mkdtemp()
for name, text in APPS.items():
    p = Path(tmp) / "applications" / name
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text)
os.environ["XDG_DATA_HOME"] = tmp
os.environ["XDG_DATA_DIRS"] = tmp
os.environ["LC_ALL"] = "de_DE.UTF-8"
os.environ.pop("LANGUAGE", None)

from gi.repository import GLib

from mars_shell.panels.notifications import card, model, server

rng = random.Random(20261114)
out = [{"fn": "apps", "in": APPS, "out": None}]


def case(fn, inp, result):
    out.append({"fn": fn, "in": inp, "out": result})


def variant(kind, value):
    if kind == "image":
        w, h, alpha = value
        stride = w * (4 if alpha else 3)
        return GLib.Variant("(iiibiiay)", (w, h, stride, alpha, 8, 4 if alpha else 3, bytes(stride * h)))
    return GLib.Variant(kind, value)


def call(app, icon, summary, body, actions, hints, timeout, replaces=0):
    v = {k: variant(t, x) for k, (t, x) in hints.items()}
    return GLib.Variant("(susssasa{sv}i)", (app, replaces, icon, summary, body, actions, v, timeout))


def note_json(n):
    img = None
    if n.image is not None:
        img = n.image.path if n.image.path else f"data:{n.image.width}x{n.image.height}"
    return {"app": n.app, "app_id": n.app_id, "icon": n.icon, "summary": n.summary, "body": n.body,
            "actions": [list(a) for a in n.actions], "default": n.default, "urgency": n.urgency,
            "timeout": n.timeout, "transient": n.transient, "resident": n.resident, "image": img,
            "code": n.code}


VIA = "⁣"
APP_NAMES = ["fakeapp", "FakeApp", "full", "hidden", "tryexec", "sub-dir", "LOWER", "noicon", "link",
             "notify-send", "", "Firefox", "fakeapp.desktop"]
ENTRIES = [None, "fakeapp", "full", "LOWER", "sub-dir", "hidden", "nothing-here", "", "noicon"]
ICONS = ["", "dialog-information", "/etc/os-release", "/nonexistent/x.png", "file:///etc/os-release",
         "file:///nonexistent.png", "mail-unread-symbolic"]
SUMMARIES = ["Hello", "", f"WhatsApp{VIA}Eve", f" {VIA}empty via", f"Telegram {VIA} Saved", "Your code",
             "a\nb  c", f"{VIA}x"]
BODIES = ["", "Your verification code is 123456", "Code: 123-456", "OTP 1234567890 no", "PIN 12.3456",
          "<b>login</b> code <i>9876</i>", "plain text", "token 4321/", "sign-in 5555", "signin 00000000",
          "Version 1.2.3456 released"]
ACTIONS = [[], ["default", "Open"], ["reply", "Reply", "default", ""], ["a", "A", "b", "B", "c", "C", "d", "D"],
           ["odd"], ["default", "x", "default", "y"]]
TIMEOUTS = [-1, 0, 5000, -5]


def random_hints():
    h = {}
    if rng.random() < 0.6:
        h["urgency"] = (rng.choice(["y", "i", "u"]), rng.choice([0, 1, 2]))
    if (e := rng.choice(ENTRIES)) is not None:
        h["desktop-entry"] = ("s", e)
    if rng.random() < 0.3:
        h[rng.choice(["image-path", "image_path"])] = ("s", rng.choice(ICONS[1:]))
    if rng.random() < 0.15:
        h[rng.choice(["image-data", "image_data", "icon_data"])] = ("image", (rng.choice([1, 300]), rng.choice([1, 200]), rng.random() < 0.5))
    if rng.random() < 0.3:
        h["transient"] = rng.choice([("b", True), ("b", False), ("i", 1), ("i", 0)])
    if rng.random() < 0.2:
        h["resident"] = rng.choice([("b", True), ("b", False)])
    if rng.random() < 0.3:
        k = rng.choice(["x-canonical-private-synchronous", "synchronous", "x-dunst-stack-tag"])
        h[k] = rng.choice([("s", "vpn"), ("s", ""), ("i", 3)])
    return h


for _ in range(600):
    inp = {"app": rng.choice(APP_NAMES), "icon": rng.choice(ICONS), "summary": rng.choice(SUMMARIES),
           "body": rng.choice(BODIES), "actions": rng.choice(ACTIONS), "hints": random_hints(),
           "timeout": rng.choice(TIMEOUTS)}
    params = call(inp["app"], inp["icon"], inp["summary"], inp["body"], inp["actions"], inp["hints"], inp["timeout"])
    try:
        n = model.parse(7, params)
    except Exception as e:
        case("parse", inp, {"error": type(e).__name__})
        continue
    case("parse", inp, note_json(n))
    case("sync", inp["hints"], server.Server.sync_key(params))

CODE_TEXTS = [
    ("Your code", "is 123456"), ("Login", "123 456 is it"), ("Verify", "12-345-678"), ("PIN", "1.2345"),
    ("OTP", "3141 and 2718"), ("", "Your verification code: 0042"), ("Code", "9999999999"), ("Code", "x123456"),
    ("Code", "123456x"), ("Codex", "123456"), ("barcode", "123456"), ("2FA", "٣٤٥٦٧٨"), ("sign in", "a 7777 b"),
    ("Sign-In", "12345"), ("signxin", "12345"), ("token", "<b>123456</b>"), ("Token", "<a href=\"x\">5678</a>"),
    ("Password", "reset at 10:30, code 4444"), ("code", "1234,"), ("code", "1234."), ("code", ",1234"),
    ("code", "-1234"), ("code", "1234-"), ("code", "123 4567"), ("CODE", "ＡＢ 123456"), ("verification", "12345678901"),
]
for s, b in CODE_TEXTS:
    case("code", [s, b], model.one_time_code(s, b))
PIECES = ["code", "Code", "otp", " ", "\n", "123", "4567", "-", ".", ",", ":", "/", "x", "<b>", "</b>", "9",
          "login", "sign in", "verify", "١٢٣٤", "pin", "ok"]
for _ in range(400):
    s = "".join(rng.choice(PIECES) for _ in range(rng.randint(0, 6)))
    b = "".join(rng.choice(PIECES) for _ in range(rng.randint(0, 10)))
    case("code", [s, b], model.one_time_code(s, b))

BODY_TEXTS = [
    "", "plain", "<b>bold</b> and <i>it</i> and <u>u</u>", "<a href=\"https://x\">link</a>", "a & b", "a &amp; b",
    "1 < 2", "x > y", "<B>caps</B>", "<img src=\"x\"/>text", "<IMG SRC=x>t", "line<br>break<BR/>again<br />x",
    "para\n\nnext", "  spaced\n  out  ", "<span weight=\"bold\">s</span>", "<span foo=\"x\">s</span>",
    "<span color=\"red\">r</span>", "<span color=\"#ff0000\">r</span>", "<span color=\"notacolor\">r</span>",
    "<tt>t</tt> <s>s</s> <sub>1</sub> <sup>2</sup> <small>s</small> <big>b</big>", "<i>unclosed",
    "<b><i>x</b></i>", "&#65;&#x42;", "&nbsp;", "&unknown;", "&", "<p>para</p>", "<markup>m</markup>",
    "<b attr=\"1\">x</b>", "<span font_desc=\"Sans 12\">f</span>", "<span size=\"large\">l</span>",
    "<span size=\"12345\">n</span>", "<span style=\"italic\">i</span>", "<span underline=\"single\">u</span>",
    "<span background=\"#00f\">b</span>", "<span weight=\"heavy\">w</span>", "<span weight=\"700\">w</span>",
    "<span weight=\"heavyish\">w</span>", "<b>a</b><b>b</b>", "<!-- c -->x", "<![CDATA[x]]>", "x</b>",
    "text with 'quotes' and \"double\"", "<span>bare</span>", "<i/>", "&lt;b&gt;escaped&lt;/b&gt;", "emoji 😀 <b>ok</b>",
    "Мария: <b>Привет</b>", "a\tb", "\r\nx\r\n", "<a>no href</a>",
]
for t in BODY_TEXTS:
    case("markup", t, card.markup(t))
FRAG = ["<b>", "</b>", "<i>", "</i>", "<u>", "</u>", "word", " ", "&", "&amp;", "<", ">", "<br>", "\n", "x",
        "<span weight=\"bold\">", "</span>", "<img src=y>", "&#169;", "😀"]
for _ in range(500):
    t = "".join(rng.choice(FRAG) for _ in range(rng.randint(0, 8)))
    case("markup", t, card.markup(t))

target = HERE / "notify.jsonl"
with open(target, "w") as f:
    for c in out:
        f.write(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n")
print(f"{len(out) - 1} cases -> {target}", file=sys.stderr)
