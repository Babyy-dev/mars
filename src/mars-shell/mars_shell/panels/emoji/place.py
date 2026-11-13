"""Where the picker opens: under the text caret (src/mars-caret), else by the
pointer, else centered on the focused window; always on screen.
"""

import json
import os
import socket as socketlib
import subprocess
from pathlib import Path

EDGE = 10  # px, least gap between the picker and the screen edge
GAP = 8    # px, between the caret (or pointer) and the picker


def hypr(command: str, fallback: bool = True) -> dict | list | None:
    """Hyprland IPC straight over its socket (~0.5ms; spawning hyprctl is ~5ms each)."""
    sock = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "hypr" / os.environ.get(
        "HYPRLAND_INSTANCE_SIGNATURE", "") / ".socket.sock"
    try:
        with socketlib.socket(socketlib.AF_UNIX, socketlib.SOCK_STREAM) as s:
            s.settimeout(0.5)
            s.connect(str(sock))
            s.sendall(f"j/{command}".encode())
            out = b"".join(iter(lambda: s.recv(65536), b""))
        return json.loads(out)
    except Exception:
        if not fallback:
            return None
        try:
            out = subprocess.run(["hyprctl", command, "-j"], capture_output=True, check=True).stdout
            return json.loads(out)
        except Exception:
            return None


def placement(width: int, height: int, typed: bool = True) -> tuple[str | None, int, int, tuple[float, float]]:
    """(monitor connector, x, y, origin): the popover's top-left in monitor-local logical px,
    and the point inside it nearest the caret (or pointer), which it grows out of.
    Under the text caret (above it if there's no room below), else under the pointer when
    it's over the focused window, else centered on that window; always on screen. typed=False:
    from the pointer, wherever it is (asked by a click, not by typing: on a message, or on
    the call card, which is no window)."""
    mons = hypr("monitors") or []
    caret = (hypr("marscaret", fallback=False) or {}) if typed else {}  # src/mars-caret plugin
    win = hypr("activewindow") or {}
    if caret.get("active") and "x" in caret:
        ax, top, bottom = caret["x"], caret["y"], caret["y"] + max(caret["h"], 1)
    else:
        ptr = hypr("cursorpos") or {}
        ax, top = ptr.get("x"), ptr.get("y")
        bottom = top
        if win.get("at") and (typed or ax is None):
            (wx, wy), (ww, wh) = win["at"], win["size"]
            if ax is None or not (wx <= ax < wx + ww and wy <= top < wy + wh):
                ax = wx + ww // 2 - width // 2 + 24
                top = bottom = wy + wh // 2 - height // 2 - GAP
    if ax is None:
        return None, EDGE, EDGE, (width / 2, 0)

    def size(m):
        w, h = m["width"] / m["scale"], m["height"] / m["scale"]
        return (h, w) if m.get("transform", 0) % 2 else (w, h)

    mon = next((m for m in mons if m["x"] <= ax < m["x"] + size(m)[0] and m["y"] <= top < m["y"] + size(m)[1]),
               next((m for m in mons if m.get("focused")), mons[0] if mons else None))
    if mon is None:
        return None, EDGE, EDGE, (width / 2, 0)
    mw, mh = size(mon)
    top, bottom, ax = top - mon["y"], bottom - mon["y"], ax - mon["x"]
    y = bottom + GAP if bottom + GAP + height <= mh - EDGE else top - GAP - height
    x = ax - 24  # the first emoji column sits right under the caret
    x = max(EDGE, min(int(x), int(mw - width - EDGE)))
    y = max(EDGE, min(int(y), int(mh - height - EDGE)))
    origin = (max(0, min(ax - x, width)), 0 if y >= bottom else height)  # below the caret: grow down
    return mon["name"], x, y, origin
