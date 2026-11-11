"""Typing the text where the user is.

Through mars-caret (projects/mars-caret), an input method: it commits text straight into
the focused text field (instant, no clipboard, any character), and can show the words in
progress there as preedit, the underlined text an input method shows before it types.

An app that doesn't take input-method text (X11, some Electron fields) gets it pasted: the
clipboard holds it for a moment (marked sensitive, so cliphist keeps it out of the history),
Ctrl+V (Ctrl+Shift+V in a terminal), then the clipboard gets back what it had. Typing key by
key (wtype) is the last resort: ~5 ms a character, and Electron apps drop keys from it.
"""
import json
import os
import socket
import subprocess
import time

from .paths import CARET, RUNTIME

CHUNK = 4000  # mars-caret reads at most 4096 bytes per request


def field_active():
    """Whether a text field that takes input-method text has focus right now."""
    try:
        return (RUNTIME / "mars-caret").read_text().split()[0] == "1"
    except (OSError, IndexError):
        return False


def _chunks(text):
    data = text.encode()
    while data:
        if len(data) <= CHUNK:
            yield data.decode()
            return
        cut = data.rfind(b" ", 0, CHUNK)
        if cut <= 0:
            cut = CHUNK
            while cut and (data[cut] & 0xC0) == 0x80:  # not inside a UTF-8 character
                cut -= 1
        yield data[:cut].decode()
        data = data[cut:]


def _ask(request):
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
            s.settimeout(1)
            s.connect(str(CARET))
            s.sendall(request)
            s.shutdown(socket.SHUT_WR)
            return s.recv(16).strip() == b"ok"
    except OSError:
        return False


def commit(text):
    """Into the active field at once (and the preedit goes). False: no field took it."""
    # empty text still goes: committing nothing is what clears the preedit
    return all(_ask(b"\x01now\n" + part.encode()) for part in (list(_chunks(text)) or [""]))


def around():
    """The text around the cursor in the active field, or None: no field, a password field,
    or an app that doesn't send it. Up to ~4000 bytes."""
    try:
        with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
            s.settimeout(1)
            s.connect(str(CARET))
            s.sendall(b"\x01around\n")
            s.shutdown(socket.SHUT_WR)
            data = b""
            while chunk := s.recv(8192):
                data += chunk
    except OSError:
        return None
    head, _, text = data.partition(b"\n")
    return text.decode(errors="replace") if head.startswith(b"ok") else None


def preedit(text):
    """Show text as in progress in the active field ("" clears it). Only the end of a
    long one fits."""
    data = text.encode()[-(CHUNK - 16):]
    while data and (data[0] & 0xC0) == 0x80:
        data = data[1:]
    return _ask(b"\x01preedit\n" + data)


ENV = {k: v for k, v in os.environ.items() if k != "LD_PRELOAD"}
# Paste is Ctrl+Shift+V in these (Ctrl+V is something else in a terminal)
TERMINALS = {"com.mitchellh.ghostty", "ghostty", "kitty", "foot", "alacritty", "org.wezfurlong.wezterm",
             "konsole", "org.gnome.terminal", "org.gnome.console", "xterm"}
PASTE_SETTLE_S = 0.25  # before the clipboard gets its old contents back: the app reads it first


def _run(*argv, data=None, timeout=2):
    # wl-copy stays behind to serve the clipboard: with its output captured, this would
    # wait for it (its pipes stay open), so it gets none
    out = subprocess.DEVNULL if argv[0] == "wl-copy" else subprocess.PIPE
    try:
        return subprocess.run(argv, input=data, stdout=out, stderr=out, env=ENV, timeout=timeout)
    except (OSError, subprocess.TimeoutExpired):
        return None


def _focused_class():
    r = _run("hyprctl", "activewindow", "-j")
    try:
        return json.loads(r.stdout).get("class", "").lower() if r else ""
    except ValueError:
        return ""


def focused_class():
    """The focused window's class, lowercase ("firefox", "code"): where a dictation went."""
    return _focused_class()


def paste(text):
    """Through the clipboard, which gets its old contents back afterwards."""
    types = _run("wl-paste", "--list-types")
    kind = types.stdout.decode().split("\n")[0].strip() if types and types.returncode == 0 else ""
    saved = _run("wl-paste", "--no-newline", "--type", kind) if kind else None
    copy = _run("wl-copy", "--sensitive", "--type", "text/plain;charset=utf-8", data=text.encode())
    if not copy or copy.returncode != 0:
        return False
    keys = ["-M", "ctrl", "-M", "shift", "-k", "v", "-m", "shift", "-m", "ctrl"] \
        if _focused_class() in TERMINALS else ["-M", "ctrl", "-k", "v", "-m", "ctrl"]
    ok = _run("wtype", *keys)
    time.sleep(PASTE_SETTLE_S)
    if saved and saved.returncode == 0:
        _run("wl-copy", "--type", kind, data=saved.stdout)
    else:
        _run("wl-copy", "--clear")
    return bool(ok and ok.returncode == 0)


def wtype(text):
    r = _run("wtype", "--", text, timeout=60)
    return bool(r and r.returncode == 0)


def type_text(text):
    """Returns how it went in: 'commit', 'paste' or 'wtype' (or None if nothing could)."""
    if commit(text):
        return "commit"
    if paste(text):
        return "paste"
    return "wtype" if wtype(text) else None
