"""What the OSD's commands do (volume, mic, brightness, player, show, level), and the
pop-ups they ask for. No GTK: the panel runs these on its worker thread, and the command
line (__main__.py) runs them when mars-shell isn't there.

A pop-up is a dict:
  {"kind": "message", "icon": NAME, "text": STR}
  {"kind": "level", "icon": NAME, "value": 0..1, "before": 0..1 | None, "muted": bool,
   "push": -1 | 0 | 1 (pushed past the end), "number": bool (show the %),
   "control": "volume" | "brightness" (the bar can be dragged), "steps": N (segments)}
"""

import subprocess
import sys
import time
from pathlib import Path

STEP = 5        # % per up/down press
SINK, SOURCE = "@DEFAULT_AUDIO_SINK@", "@DEFAULT_AUDIO_SOURCE@"
BACKLIGHT = Path("/sys/class/backlight")

PLAYER = {
    "next": ("media-skip-forward-symbolic", "Next"),
    "previous": ("media-skip-backward-symbolic", "Previous"),
}


def run(*cmd: str) -> str:
    try:
        return subprocess.run(cmd, capture_output=True, text=True, timeout=3).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def step_of(arg: str) -> tuple[bool, int]:
    """'up' / 'down' / '+N' / '-N' -> (up?, percent)"""
    if arg in ("up", "down"):
        return arg == "up", STEP
    return not arg.startswith("-"), abs(int(arg))


# ── volume and microphone ──

def read_volume(target: str) -> tuple[float, bool]:
    out = run("wpctl", "get-volume", target).split()  # "Volume: 0.45 [MUTED]"
    try:
        return float(out[1]), "[MUTED]" in out
    except (IndexError, ValueError):
        return 0.0, False


def volume(arg: str):
    before, muted = read_volume(SINK)
    push = 0
    if arg == "mute":
        run("wpctl", "set-mute", SINK, "toggle")
    else:
        up, pct = step_of(arg)
        if up and before >= 0.995:
            push = 1
        elif not up and before <= 0.005:
            push = -1
        else:
            run("wpctl", "set-volume", "-l", "1.0", SINK, f"{pct}%{'+' if up else '-'}")
        if up and muted:  # raising the volume unmutes, as on a phone
            run("wpctl", "set-mute", SINK, "0")
    value, muted = read_volume(SINK)
    yield {"kind": "level", "icon": "speaker", "value": value, "before": before,
           "muted": muted, "push": push, "number": True, "control": "volume"}


def mic(_arg: str = "mute"):
    run("wpctl", "set-mute", SOURCE, "toggle")
    _, muted = read_volume(SOURCE)
    yield {"kind": "message",
           "icon": "microphone-disabled-symbolic" if muted else "audio-input-microphone-symbolic",
           "text": "Microphone off" if muted else "Microphone on"}


# ── brightness ──

def backlight() -> Path | None:
    devices = sorted(BACKLIGHT.iterdir()) if BACKLIGHT.is_dir() else []
    return devices[0] if devices else None


def read_brightness(dev: Path) -> tuple[int, int]:
    return int((dev / "brightness").read_text()), int((dev / "max_brightness").read_text())


def floor_of(top: int) -> int:
    return max(1, round(top * 0.01))  # never all the way off


def brightness(arg: str):
    dev = backlight()
    if not dev:
        return
    now, top = read_brightness(dev)
    floor = floor_of(top)
    up, pct = step_of(arg)
    push = 0
    if up and now >= top:
        push = 1
    elif not up and now <= floor:
        push = -1
    else:
        run("brightnessctl", "-q", "-d", dev.name, f"--min-value={floor}", "set",
            f"+{pct}%" if up else f"{pct}%-")
    after, _ = read_brightness(dev)
    yield {"kind": "level", "icon": "sun", "value": after / top, "before": now / top,
           "muted": False, "push": push, "number": True, "control": "brightness"}


def set_level(control: str, value: float, unmute: bool = False) -> None:
    """Set volume or brightness to value (0..1): dragging the pill's bar."""
    value = min(1.0, max(0.0, value))
    if control == "volume":
        run("wpctl", "set-volume", SINK, f"{value:.3f}")
        if unmute:
            run("wpctl", "set-mute", SINK, "0")
    elif control == "brightness" and (dev := backlight()):
        _, top = read_brightness(dev)
        run("brightnessctl", "-q", "-d", dev.name, "set", str(max(floor_of(top), round(value * top))))


# ── the player ──

def title() -> str:
    return run("playerctl", "metadata", "--format", "{{title}}").strip()


def player(arg: str):
    run("playerctl", arg)
    if arg == "play-pause":
        time.sleep(0.05)
        playing = run("playerctl", "status").strip() == "Playing"
        icon = "media-playback-start-symbolic" if playing else "media-playback-pause-symbolic"
        yield {"kind": "message", "icon": icon, "text": title() or ("Playing" if playing else "Paused")}
        return
    icon, label = PLAYER.get(arg, ("media-playback-start-symbolic", arg))
    yield {"kind": "message", "icon": icon, "text": label}
    time.sleep(0.3)  # the player takes a moment to report the new track
    if name := title():
        yield {"kind": "message", "icon": icon, "text": name}


# ── pop-ups other scripts ask for ──

def show(icon: str, *text: str):
    yield {"kind": "message", "icon": icon, "text": " ".join(text)}


def level(icon: str, n: str, top: str):
    n, top = int(n), max(1, int(top))
    yield {"kind": "level", "icon": icon, "value": n / top, "before": None, "muted": False,
           "push": 0, "number": False, "steps": top if top <= 12 else 0}


ACTIONS = {"volume": volume, "mic": mic, "brightness": brightness, "player": player,
           "show": show, "level": level}


def act(args: list[str]):
    """The pop-ups an action asks for, as it does it (an iterator)."""
    try:
        yield from ACTIONS[args[0]](*args[1:])
    except (IndexError, KeyError, TypeError, ValueError, OSError) as e:
        print(f"mars-osd: {' '.join(args)}: {e!r}", file=sys.stderr, flush=True)
