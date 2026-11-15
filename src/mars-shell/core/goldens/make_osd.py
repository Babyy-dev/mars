#!/usr/bin/env python3
"""Goldens for the osd and display modules, from today's Python (INTERFACE.md 7.1).

    python3 -I goldens/make_osd.py      (from core/; writes goldens/osd.jsonl)

osd/actions.py's act() run for real over stand-ins: a mixer with the in-shell client's
semantics (shared/audio.py: nudge clamps to 0..1, set_muted(None) toggles), a backlight
in a temp sysfs tree whose brightnessctl is a recorder that moves the value to what the
case says it would, and playerctl answering the case's status and titles (sleeps
skipped). Each case records the calls the action made and the pop-ups it yielded. Also
the launcher's brightness percent (settings.py's now()) and the night light's reading.

Cases: "volume", "mic", "brightness", "player", "show", "level", "bad" (args act() refuses),
"percent" (the launcher's brightness number).
"""

import json
import random
import sys
import tempfile
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from mars_shell.panels.osd import actions

R = random.Random(20261115)
OUT = []
TMP = Path(tempfile.mkdtemp())
actions.time.sleep = lambda s: None


class Mixer:
    """The in-shell client's four methods (audio.Audio), with a state and a call log."""

    def __init__(self, vol, muted):
        self.vol, self.muted, self.calls = vol, muted, []

    def level(self, kind):
        return self.vol, self.muted

    def nudge(self, kind, delta):
        self.calls.append(["nudge", kind, delta])
        self.vol = min(1.0, max(0.0, self.vol + delta))

    def set_level(self, kind, value):
        self.calls.append(["set_level", kind, value])
        self.vol = value

    def set_muted(self, kind, muted):
        self.calls.append(["set_muted", kind, muted])
        self.muted = (not self.muted) if muted is None else muted


def record(case, gen):
    try:
        case["shows"] = list(gen)
    except Exception as e:
        case["raised"] = type(e).__name__
    OUT.append(case)


ARGS = ["up", "down", "+1", "-1", "+5", "-5", "+10", "-25", "+0", "-0", "+100", "mute", "7", "x", "", "+x", "--5"]
VOLS = [0.0, 0.004, 0.005, 0.0051, 0.02, 0.05, 0.3, 0.5, 0.95, 0.99, 0.994, 0.995, 0.996, 1.0, 1.3]


def volumes():
    for arg in ARGS:
        for vol in VOLS + [R.random() for _ in range(3)]:
            for muted in (False, True):
                m = Mixer(vol, muted)
                case = {"case": "volume", "args": ["volume", arg], "vol": vol, "muted": muted}
                record(case, actions.act(["volume", arg], mixer=m))
                case["calls"], case["after"] = m.calls, [m.vol, m.muted]
    for muted in (False, True):
        m = Mixer(0.4, muted)
        case = {"case": "mic", "args": ["mic"], "vol": 0.4, "muted": muted}
        record(case, actions.act(["mic"], mixer=m))
        case["calls"], case["after"] = m.calls, [m.vol, m.muted]
        m = Mixer(0.4, muted)
        case = {"case": "mic", "args": ["mic", "mute"], "vol": 0.4, "muted": muted}
        record(case, actions.act(["mic", "mute"], mixer=m))
        case["calls"], case["after"] = m.calls, [m.vol, m.muted]


def brightness():
    root = TMP / "backlight"
    for n, (top, now) in enumerate([(400, 12), (400, 400), (400, 4), (400, 3), (400, 5), (255, 1), (255, 0), (255, 255),
                                    (96000, 960), (96000, 959), (96000, 48000), (1, 1), (1, 0), (7, 3), (50, 1)]
                                   + [(t, R.randint(0, t)) for t in (400, 96000, 255, 19393) for _ in range(5)]):
        for arg in ["up", "down", "+1", "-1", "+5", "-5", "+30", "-30", "+0", "x"]:
            dev = root / f"case{n}{arg}" / R.choice(["intel_backlight", "acpi_video0", "amdgpu_bl1"])
            dev.mkdir(parents=True, exist_ok=True)
            (dev / "brightness").write_text(f"{now}\n")
            (dev / "max_brightness").write_text(f"{top}\n")
            after = R.choice([now, min(top, now + 20), max(0, now - 20), top, 1])
            calls = []

            def run(*cmd, dev=dev, after=after, calls=calls):
                calls.append(list(cmd))
                (dev / "brightness").write_text(f"{after}\n")
                return ""
            actions.run = run
            actions.BACKLIGHT = dev.parent
            case = {"case": "brightness", "args": ["brightness", arg], "device": dev.name, "now": now, "top": top,
                    "after_run": after}
            record(case, actions.act(["brightness", arg]))
            case["calls"] = calls
    actions.BACKLIGHT = TMP / "none"
    case = {"case": "brightness", "args": ["brightness", "up"], "device": None, "now": None, "top": None, "after_run": None}
    record(case, actions.act(["brightness", "up"]))
    case["calls"] = []


def players():
    for arg in ["play-pause", "next", "previous", "stop", "open"]:
        for status in ["Playing", "Paused", "Stopped", ""]:
            for title in ["Song", "", "  Spaced  "]:
                calls = []

                def playerctl(*args, status=status, title=title, calls=calls):
                    calls.append(list(args))
                    if args[:1] == ("status",):
                        return status + "\n"
                    if args[:1] == ("metadata",):
                        return title + "\n"
                    return ""
                actions.playerctl = playerctl
                case = {"case": "player", "args": ["player", arg], "status": status, "title": title}
                record(case, actions.act(["player", arg]))
                case["calls"] = calls


def shows():
    for args in (["show", "night-light-symbolic", "Night", "light", "on"], ["show", "x"], ["show", "x", ""],
                 ["show", "camera-disabled-symbolic", "Camera off"], ["show"]):
        record({"case": "show", "args": args}, actions.act(args))
    for args in (["level", "keyboard-brightness-symbolic", "2", "3"], ["level", "k", "0", "0"], ["level", "k", "5", "12"],
                 ["level", "k", "5", "13"], ["level", "k", "-1", "3"], ["level", "k", "x", "3"], ["level", "k", "1"],
                 ["level", "k", " 2 ", "+4"], ["level", "k", "2", "-4"], ["level", "k", "1_0", "20"]):
        record({"case": "level", "args": args}, actions.act(args))
    for args in (["nope"], ["volume"], ["brightness"], ["player"]):
        record({"case": "bad", "args": args}, actions.act(args, mixer=Mixer(0.5, False)) if args[0] in ACTIONS_MIXED
               else actions.act(args))


ACTIONS_MIXED = actions.MIXED


def percents():
    for top in (400, 255, 96000, 1, 0, 7):
        for level in sorted({0, 1, top // 2, top, max(0, top - 1), R.randint(0, max(1, top)), 5, 6}):
            out = round(100 * level / top) if top else None
            OUT.append({"case": "percent", "level": level, "top": top, "out": out,
                        "floor": actions.floor_of(top) if top else None})


def main():
    volumes()
    brightness()
    players()
    shows()
    percents()
    path = HERE / "osd.jsonl"
    with open(path, "w") as f:
        for c in OUT:
            f.write(json.dumps(c, ensure_ascii=False) + "\n")
    print(f"{len(OUT)} cases -> {path}")


if __name__ == "__main__":
    main()
