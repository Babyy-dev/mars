"""What the OSD's commands do (volume, mic, brightness, player, show, level), and the
pop-ups they ask for. No GTK: the panel runs these on its worker thread, and the command
line (__main__.py) runs them when mars-shell isn't there.

Volume and mic go through a mixer: in mars-shell, its WirePlumber client (the Sound
panel's audio.Audio, on the main thread: a key press costs no subprocess); without it,
Wpctl here, which runs wpctl.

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

from mars_shell.panels.media.common import read_choice  # (no gi: the command line uses this too)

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

class Wpctl:
    """The mixer without mars-shell: the default output ("sink") or input ("source")
    through wpctl. audio.Audio has the same four methods."""

    TARGET = {"sink": SINK, "source": SOURCE}

    def level(self, kind: str) -> tuple[float, bool]:
        out = run("wpctl", "get-volume", self.TARGET[kind]).split()  # "Volume: 0.45 [MUTED]"
        try:
            return float(out[1]), "[MUTED]" in out
        except (IndexError, ValueError):
            return 0.0, False

    def nudge(self, kind: str, delta: float) -> None:
        pct = round(abs(delta) * 100)
        run("wpctl", "set-volume", "-l", "1.0", self.TARGET[kind], f"{pct}%{'+' if delta > 0 else '-'}")

    def set_level(self, kind: str, value: float) -> None:
        run("wpctl", "set-volume", self.TARGET[kind], f"{value:.3f}")

    def set_muted(self, kind: str, muted: bool | None) -> None:
        """muted None toggles it."""
        run("wpctl", "set-mute", self.TARGET[kind], "toggle" if muted is None else str(int(muted)))


WPCTL = Wpctl()


def volume(arg: str, mixer=WPCTL):
    before, muted = mixer.level("sink")
    push = 0
    if arg == "mute":
        mixer.set_muted("sink", None)
    else:
        up, pct = step_of(arg)
        if up and before >= 0.995:
            push = 1
        elif not up and before <= 0.005:
            push = -1
        else:
            mixer.nudge("sink", pct / 100 if up else -pct / 100)
        if up and muted:  # raising the volume unmutes, as on a phone
            mixer.set_muted("sink", False)
    value, muted = mixer.level("sink")
    yield {"kind": "level", "icon": "speaker", "value": value, "before": before,
           "muted": muted, "push": push, "number": True, "control": "volume"}


def mic(_arg: str = "mute", mixer=WPCTL):
    mixer.set_muted("source", None)
    _, muted = mixer.level("source")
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


def set_level(control: str, value: float, unmute: bool = False, mixer=WPCTL) -> None:
    """Set volume or brightness to value (0..1): dragging the pill's bar."""
    value = min(1.0, max(0.0, value))
    if control == "volume":
        mixer.set_level("sink", value)
        if unmute:
            mixer.set_muted("sink", False)
    elif control == "brightness" and (dev := backlight()):
        _, top = read_brightness(dev)
        run("brightnessctl", "-q", "-d", dev.name, "set", str(max(floor_of(top), round(value * top))))


# ── the player ──

def playerctl(*args: str) -> str:
    """playerctl on the player the bar and the media panel show (mars-media's choice), so a
    headset's buttons act on what's on screen; playerctl's own pick if that one is gone."""
    if name := read_choice():
        try:
            done = subprocess.run(["playerctl", "-p", name, *args], capture_output=True, text=True, timeout=3)
            if done.returncode == 0:
                return done.stdout
        except (OSError, subprocess.TimeoutExpired):
            pass
    return run("playerctl", *args)


def title() -> str:
    return playerctl("metadata", "--format", "{{title}}").strip()


def player(arg: str):
    playerctl(arg)
    if arg == "play-pause":
        time.sleep(0.05)
        playing = playerctl("status").strip() == "Playing"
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
MIXED = ("volume", "mic")  # the actions that take a mixer


def act(args: list[str], mixer=None):
    """The pop-ups an action asks for, as it does it (an iterator). mixer: what volume
    and mic go through (Wpctl if None)."""
    try:
        extra = {"mixer": mixer} if mixer is not None and args[0] in MIXED else {}
        yield from ACTIONS[args[0]](*args[1:], **extra)
    except (IndexError, KeyError, TypeError, ValueError, OSError) as e:
        print(f"mars-osd: {' '.join(args)}: {e!r}", file=sys.stderr, flush=True)
