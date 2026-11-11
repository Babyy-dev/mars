"""What the screen shows while dictating.

For now, mars-shell's OSD: it hides itself 1.5 s after the last message, so while listening
the daemon repeats it. The dictation's own indicator replaces this (PLAN.md).
"""
import os
import subprocess
from pathlib import Path

SEND = Path.home() / ".local/bin/mars-shell-send"
ENV = {k: v for k, v in os.environ.items() if k != "LD_PRELOAD"}

STATES = {
    "listening": ("audio-input-microphone-symbolic", "Listening"),
    "hands-free": ("audio-input-microphone-symbolic", "Hands-free · press to finish"),
    "loading": ("audio-input-microphone-symbolic", "Listening (getting ready)"),
    "working": ("document-edit-symbolic", "Writing…"),
    "muted": ("microphone-disabled-symbolic", "Microphone is muted"),
    "nothing-yet": ("edit-paste-symbolic", "Nothing dictated yet"),
    "failed": ("dialog-warning-symbolic", "Couldn't type the text"),
}


def show(state):
    if state not in STATES or not SEND.exists():
        return
    icon, text = STATES[state]
    subprocess.Popen([str(SEND), "send", "osd", "show", icon, text], env=ENV,
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def level(rms):
    """Mic level while listening, 0..~0.3. Unused until the indicator can draw it."""


def live(text):
    """The text so far, while talking. Unused until there's somewhere to show it."""


def hide():
    """The OSD leaves on its own."""
