"""The bar's shield. The daemon writes its JSON (bar_json) to a file whenever it changes,
and mars-shell's bar (panels/bar/sources.py) follows that file.
"""

import json

from .places import describe
from .state import BAR, load_state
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
