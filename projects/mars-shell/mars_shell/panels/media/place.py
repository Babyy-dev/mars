"""Where the panel hangs: centred under the bar's media module, kept on screen, and the
point it grows out of (where you clicked the bar, or the module's middle). Our bar
(panels/bar) says where its title is; with waybar instead (the fallback bar), which can't,
module_span() lays out what's left of the module the way waybar does.
"""

import json
import os
import re
import socket
import time
from pathlib import Path

import gi

gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import GLib, Pango, PangoCairo  # noqa: E402

from mars_shell.shared.window import GAP, WAYBAR_HEIGHT  # noqa: E402

WAYBAR_CONFIG = Path.home() / ".config/waybar/config.jsonc"
# keep in sync with waybar/style.css (see module_span)
WAYBAR_FONT = "GeistMono Nerd Font Propo"
WAYBAR_MARGIN = 15        # .modules-left margin-left
WAYBAR_CLOCK_MARGIN = 6   # #clock margin-left
WAYBAR_MEDIA_MARGIN = 20  # #custom-media margin-left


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


def place(text: str, width: int) -> tuple[int, float]:
    """(the card's left edge, the x it grows out of as a fraction of its width) for a
    card `width` wide under the media module showing `text` (its markup)."""
    span = bar_span() or (module_span(text) if text else None)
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
        if 0 <= y <= WAYBAR_HEIGHT and 0 <= x <= screen:
            origin = x
    return left, min(1.0, max(0.0, (origin - left) / width))


def bar_span() -> tuple[float, float] | None:
    """(left edge, width) of the title on our own bar (panels/bar), which knows exactly."""
    try:
        from mars_shell.panels.bar.panel import media_span
    except ImportError:
        return None
    return media_span()


def module_span(text: str) -> tuple[int, int] | None:
    """(left edge, width) of the bar's media module showing `text` (its markup).
    Waybar can't say where its modules are, so lay out what's left of it the way
    waybar does: the logo and clock text (from its config) measured in its font,
    plus its margins and spacing. Matches a screenshot of the bar to the pixel."""
    try:
        conf = json.loads(strip_jsonc(WAYBAR_CONFIG.read_text()))
        order = conf["modules-left"]
        ctx = PangoCairo.FontMap.get_default().create_context()

        def width(text: str, size: int, markup: bool = False) -> int:
            layout = Pango.Layout.new(ctx)
            layout.set_font_description(Pango.FontDescription.from_string(f"{WAYBAR_FONT} {size}px"))
            (layout.set_markup if markup else layout.set_text)(text, -1)
            return layout.get_pixel_extents()[1].width

        x = WAYBAR_MARGIN
        for name in order[: order.index("custom/media")]:
            if name == "custom/logo":
                x += width(conf[name]["format"], 18)
            elif name == "clock":
                fmt = conf[name]["format"].removeprefix("{:").removesuffix("}")
                x += WAYBAR_CLOCK_MARGIN + width(time.strftime(fmt), 12)
            else:
                return None  # something we don't know how to measure
            x += conf.get("spacing", 0)
        return x + WAYBAR_MEDIA_MARGIN, width(text, 12, markup=True)
    except (OSError, ValueError, KeyError, TypeError, GLib.Error):
        return None


def strip_jsonc(text: str) -> str:
    """Drop // comments (outside strings) so json can read waybar's config."""
    out, i, in_str = [], 0, False
    while i < len(text):
        c = text[i]
        if in_str:
            out.append(c)
            if c == "\\":
                out.append(text[i + 1])
                i += 1
            elif c == '"':
                in_str = False
        elif c == '"':
            in_str = True
            out.append(c)
        elif text.startswith("//", i):
            while i < len(text) and text[i] != "\n":
                i += 1
            continue
        else:
            out.append(c)
        i += 1
    return re.sub(r",(\s*[}\]])", r"\1", "".join(out))  # trailing commas
