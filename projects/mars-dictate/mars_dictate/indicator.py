"""What the screen shows while dictating: mars-shell's dictation panel
(mars_shell/panels/dictate), told over mars-shell's socket.

Each call is one datagram straight to $XDG_RUNTIME_DIR/mars-shell.sock ("send dictate ..."),
no subprocess: the mic level goes ~31 times a second (every 32 ms chunk) and costs a
sendto. With no mars-shell running, nothing shows and nothing breaks.

STYLE = "osd" goes back to the plain stand-in: mars-shell's OSD pill with a line of text
(it hides 1.5 s after its last message, so the daemon repeats it while listening).
"""
import os
import socket
import subprocess
import threading
from pathlib import Path

STYLE = "panel"  # or "osd"

SOCKET = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}") / "mars-shell.sock"
SEND = Path.home() / ".local/bin/mars-shell-send"
ENV = {k: v for k, v in os.environ.items() if k != "LD_PRELOAD"}
MAX_TEXT = 3000  # bytes of live text per message (the socket's reads are 4096)

STATES = {
    "listening": ("audio-input-microphone-symbolic", "Listening"),
    "hands-free": ("audio-input-microphone-symbolic", "Hands-free · press to finish"),
    "loading": ("audio-input-microphone-symbolic", "Listening (getting ready)"),
    "working": ("document-edit-symbolic", "Writing…"),
    "muted": ("microphone-disabled-symbolic", "Microphone is muted"),
    "nothing-yet": ("edit-paste-symbolic", "Nothing dictated yet"),
    "failed": ("dialog-warning-symbolic", "Couldn't type the text"),
}

_sock = None
_lock = threading.Lock()


def _send(*words):
    global _sock
    data = "\0".join(("send", "dictate") + words).encode()
    with _lock:
        try:
            if _sock is None:
                _sock = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM | socket.SOCK_CLOEXEC)
                _sock.setblocking(False)  # a busy shell drops a level, never stalls the mic
            _sock.sendto(data, str(SOCKET))
        except OSError:
            pass  # no mars-shell, or its queue is full


def show(state):
    """listening | hands-free | loading | working | muted | nothing-yet | failed"""
    if state not in STATES:
        return
    if STYLE == "panel":
        _send("state", state)
    elif SEND.exists():
        icon, text = STATES[state]
        subprocess.Popen([str(SEND), "send", "osd", "show", icon, text], env=ENV,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def level(rms):
    """Mic level while listening (RMS of the last 32 ms, 0..~0.3)."""
    if STYLE == "panel":
        _send("level", f"{rms:.4f}")


def live(text):
    """The words so far, for when they can't show in the field itself."""
    if STYLE == "panel":
        _send("live", text.encode()[-MAX_TEXT:].decode(errors="ignore"))


def learned(heard, meant):
    if STYLE == "panel":
        _send("learned", heard, meant)


def done():
    """The text went in: the panel's exit."""
    if STYLE == "panel":
        _send("done")


def hide():
    """Cancelled, or nothing to type: away without a flourish (the OSD leaves on its own)."""
    if STYLE == "panel":
        _send("hide")


def repeats():
    """Whether the daemon has to repeat show() to keep it up (the OSD's timer)."""
    return STYLE == "osd"
