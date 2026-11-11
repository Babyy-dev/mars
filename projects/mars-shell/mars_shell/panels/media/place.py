"""Where the panel hangs: centred under the bar's media module, kept on screen, and the
point it grows out of (where you clicked the bar, or the module's middle). The bar
(panels/bar) says where its title is.
"""

import json
import os
import socket
from pathlib import Path

from mars_shell.shared.window import BAR_HEIGHT, GAP


def hypr(what: str):
    """A Hyprland query's JSON, over its socket (a hyprctl process takes ~5 ms)."""
    path = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "hypr" / os.environ.get(
        "HYPRLAND_INSTANCE_SIGNATURE", "") / ".socket.sock"
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM | socket.SOCK_CLOEXEC) as s:
        s.settimeout(0.5)
        s.connect(str(path))
        s.sendall(f"j/{what}".encode())
        data = b""
        while chunk := s.recv(65536):
            data += chunk
    return json.loads(data)


def place(width: int) -> tuple[int, float]:
    """(the card's left edge, the x it grows out of as a fraction of its width) for a
    card `width` wide under the bar's media module."""
    span = bar_span()
    try:
        cursor = hypr("cursorpos")
        mon = next(m for m in hypr("monitors") if m["focused"])
        screen = (mon["height"] if mon["transform"] % 2 else mon["width"]) / mon["scale"]
    except (OSError, ValueError, StopIteration, KeyError):
        cursor, mon, screen = None, None, 0
    if not span:
        return GAP, 0.0
    centre = span[0] + span[1] / 2
    left = round(centre - width / 2)
    if screen:
        left = min(left, round(screen - width - GAP))
    left = max(GAP, left)
    origin = centre
    if cursor:  # opened from the bar: out of the spot you clicked
        x, y = cursor["x"] - mon["x"], cursor["y"] - mon["y"]
        if 0 <= y <= BAR_HEIGHT and 0 <= x <= screen:
            origin = x
    return left, min(1.0, max(0.0, (origin - left) / width))


def bar_span() -> tuple[float, float] | None:
    """(left edge, width) of the title on the bar (panels/bar), which knows exactly."""
    try:
        from mars_shell.panels.bar.panel import media_span
    except ImportError:
        return None
    return media_span()
