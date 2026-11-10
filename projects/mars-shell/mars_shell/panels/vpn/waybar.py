"""The bar's shield. The daemon writes its JSON (bar_json) to a file whenever it changes,
and the waybar module is a `tail -F` of that file: no process of ours stays running for it.
"""

import json
import os

from .places import describe
from .state import BAR, RUN_DIR, load_state
from .tunnel import status

GLYPH_OFF, GLYPH_ON = "\U000F0499", "\U000F099D"           # shield outline / shield lock
GLYPH_WAIT, GLYPH_ALERT = "\U000F0780", "\U000F0ECC"       # half shield / shield alert
GLYPHS = {"on": GLYPH_ON, "off": GLYPH_OFF, "connecting": GLYPH_WAIT, "wait": GLYPH_WAIT,
          "silent": GLYPH_ALERT, "bypassed": GLYPH_ALERT, "blocked": GLYPH_ALERT}


def bar_json() -> str:
    s, state = status(), load_state()
    where = describe(s["name"])
    if s["kind"] == "on":
        tip = [f"VPN: {where}"]
        ex = state.get("exit", {})
        if ex.get("for") == s["name"] and ex.get("ip"):
            tip.append(ex["ip"])
    elif s["kind"] in ("connecting", "wait"):
        tip = [f"Connecting to {where}…"]
    elif s["kind"] == "silent":
        tip = [f"{where} isn't responding"]
    elif s["kind"] == "bypassed":
        tip = [f"{where} is up, but traffic isn't going through it · reconnecting"]
    elif s["kind"] == "blocked":
        tip = ["VPN disconnected · internet blocked until it's back"]
    else:
        tip = ["VPN off"]
    cls = {"connecting": "wait", "silent": "blocked", "bypassed": "blocked"}.get(s["kind"], s["kind"])
    return json.dumps({"text": GLYPHS[s["kind"]], "class": cls, "alt": s["kind"], "tooltip": "\n".join(tip)},
                      ensure_ascii=False)


def write_bar(out: str) -> None:
    tmp = BAR.with_suffix(".tmp")
    tmp.write_text(out + "\n")
    tmp.replace(BAR)


def waybar() -> int:
    """tail -F the daemon's file: waybar then holds a 2 MB tail, not a Python process."""
    RUN_DIR.mkdir(parents=True, exist_ok=True)
    if not BAR.exists():
        write_bar(bar_json())
    devnull = os.open(os.devnull, os.O_WRONLY)
    os.dup2(devnull, 2)  # "file has been replaced; following new file" isn't for waybar
    os.execvp("tail", ["tail", "-n", "1", "-F", str(BAR)])
    return 1
