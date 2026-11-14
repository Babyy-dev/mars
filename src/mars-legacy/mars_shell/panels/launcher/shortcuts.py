"""Key bindings, found by what they do: "close window", "screenshot", "how do I move a
window to workspace 2". No GTK.

A row is the binding's description, with its keys at the right (what you learn from it);
Enter runs it, once the launcher has closed, so it acts on the window you were in.
Hyprland lists the bindings (`hyprctl binds`: keys and descriptions) but can't run one,
so hypr/shortcuts.lua keeps each binding's action under its keys, and
mars_run_binding("SUPER+W") runs it.

"shortcuts" (or "keys", "keybindings") lists them all.
"""

import json
import re
import threading
from dataclasses import dataclass, field

from mars_shell.shared import hypr

from .results import WORD, Result, Text, best
from .things import FILLER

GLYPH = "\U000F030C"  # a keyboard
WEIGHT = 0.8        # under an app or a setting named as well (it's the third thing you'd mean)
ASKED_WEIGHT = 1.05  # "screenshot shortcut": what you asked for
UNASKED_MAX = 3     # rows of them when you didn't ask
RUN_AFTER = 0.15    # s: the launcher's layer gone, the window you were in has the keys again
WORD_OR_BETTER = WORD * 0.95  # unasked, a word must start one of its words ("files" isn't
                              # "dotfiles")
KEYS_SHOWN = 2      # combos at a row's right (Move focus left: Super+← · Super+H)

ASK = {"shortcut", "shortcuts", "keybind", "keybinds", "keybinding", "keybindings", "hotkey",
       "hotkeys", "binding", "bindings", "key", "keys"}
# the words around a question ("how do i ... ?"), dropped like the settings' filler
QUESTION = {"how", "do", "i", "can", "what", "whats", "is", "the", "take", "press", "does",
            "which", "with", "get", "open"}

# modifier bits in `hyprctl binds`, in the order hypr/shortcuts.lua names them
MODS = [(64, "SUPER"), (4, "CTRL"), (8, "ALT"), (1, "SHIFT")]
SHOWN_MODS = {"SUPER": "Super", "CTRL": "Ctrl", "ALT": "Alt", "SHIFT": "Shift"}
# code:10..19 are the 1..0 keys, code:20 and 21 the - and = keys (bindings/tiling.lua)
CODES = {**{f"code:{10 + i}": str((i + 1) % 10) for i in range(10)}, "code:20": "-", "code:21": "="}
KEY_NAMES = {"return": "Enter", "grave": "`", "period": ".", "comma": ",", "slash": "/",
             "space": "Space", "backspace": "Backspace", "tab": "Tab", "escape": "Esc",
             "delete": "Delete", "print": "Print", "left": "←", "right": "→", "up": "↑",
             "down": "↓", "xf86audioraisevolume": "Volume Up", "xf86audiolowervolume": "Volume Down",
             "xf86audiomute": "Mute", "xf86audiomicmute": "Mic Mute", "xf86audioplay": "Play",
             "xf86audiopause": "Pause", "xf86audionext": "Next", "xf86audioprev": "Previous",
             "xf86monbrightnessup": "Brightness Up", "xf86monbrightnessdown": "Brightness Down",
             "xf86poweroff": "Power", "xf86touchpadtoggle": "Touchpad"}


@dataclass
class Shortcut:
    description: str
    keys: list[str]     # as hypr/shortcuts.lua names them: "SUPER+SHIFT+code:10"
    shown: list[str]    # as people read them: "Super+Shift+1"
    fields: list = field(init=False, repr=False, compare=False)

    def __post_init__(self):
        # its description, and each two of its words run together ("fullscreen": Force
        # full screen), ready for best()
        words_of = self.description.lower().split()
        pairs = " ".join(a + b for a, b in zip(words_of, words_of[1:]))
        self.fields = [(Text(self.description), 1.0), (Text(pairs), 0.95)]

    @property
    def keyed(self) -> bool:
        """Bound only to keys that say what they do (Mute, Play, Brightness Up): shown when
        asked for ("mute key"), not beside the setting's row, which does it and says how
        things are ("pause": Already Paused, not a Pause binding that would play)."""
        return all(k.startswith("xf86") for k in self.keys)


def load() -> list[Shortcut]:
    """The described bindings, one per description (its combos together), in config order.
    (~1 ms: read each time the launcher opens, so an edited binding shows at once.)"""
    found: dict[str, Shortcut] = {}
    for b in hypr.query("binds") or []:
        if not b.get("has_description") or b.get("mouse") or b.get("release") or b.get("submap"):
            continue
        key = b["key"] or (f"code:{b['keycode']}" if b.get("keycode") else "")
        if not key or key.startswith("switch:"):
            continue
        mods = [name for bit, name in MODS if b["modmask"] & bit]
        keys = "+".join(mods + [key.lower()])
        shown = "+".join([SHOWN_MODS[m] for m in mods] + [key_name(key)])
        s = found.setdefault(b["description"], Shortcut(b["description"], [], []))
        s.keys.append(keys)
        s.shown.append(shown)
    return list(found.values())


def key_name(key: str) -> str:
    k = key.lower()
    if k in CODES:
        return CODES[k]
    if k in KEY_NAMES:
        return KEY_NAMES[k]
    if k.startswith("xf86"):  # XF86AudioStop: "Audio Stop"
        return " ".join(re.findall(r"[A-Z][a-z]*|\d+", key[4:])) or key
    return key.upper() if len(key) == 1 else key.capitalize()


def match(shortcuts: list[Shortcut], words: list[str]) -> list[Result]:
    asked = any(w in ASK for w in words)
    terms = [w for w in words if w not in ASK and w not in QUESTION and w not in FILLER]
    if not terms:
        # "shortcuts": all of them; a bare question word alone ("how") finds nothing
        return [result(s, 50 - i * 0.01) for i, s in enumerate(shortcuts)] if asked else []
    if not asked and sum(len(t) for t in terms) < 3:
        return []  # "f", "te": an app's first letters, not a question about keys
    stems = [stem(t) for t in terms]
    # the words as typed, without their endings ("picker": Pick a color), and run together
    # ("screen shot": Screenshot); the best of them
    tries = [(terms, 1.0), (stems, 0.95)] + [(["".join(terms)], 0.95)] * (len(terms) > 1)
    out = []
    for s in shortcuts:
        if not asked and s.keyed:
            continue
        scores = [sc * w for t, w in tries if (sc := best(t, s.fields, loose=False)) is not None]
        score = max(scores, default=None)
        if score is not None and (asked or score >= WORD_OR_BETTER):
            out.append(result(s, score * (ASKED_WEIGHT if asked else WEIGHT)))
    out.sort(key=lambda r: -r.score)
    return out if asked else out[:UNASKED_MAX]


def stem(word: str) -> str:
    """picker -> pick, recording -> record, windows -> window."""
    for end in ("ing", "er", "ed", "s"):
        if word.endswith(end) and len(word) - len(end) >= 3:
            return word[: -len(end)]
    return word


def result(s: Shortcut, score: float) -> Result:
    return Result(title=s.description, kind="  ·  ".join(s.shown[:KEYS_SHOWN]), glyph=GLYPH,
                  score=score, run=lambda: run(s.keys[0]), key=f"shortcut:{s.description}")


def run(keys: str) -> None:
    """After the launcher has closed (Enter hides it right after this)."""
    threading.Timer(RUN_AFTER, hypr.eval, args=(f"mars_run_binding({json.dumps(keys)})",)).start()
