"""The theme's colors as Gdk.RGBA, for what the canvas draws itself. Widgets get their
colors (and the rest of the look) from mars-shell's design system, which app.py installs."""

import re

from gi.repository import Gdk
from mars_shell.shared.theme import COLORS_CSS

# Used only if colors.css is missing (mars-theme never ran).
FALLBACK = {
    "bg": "#2E3440", "bg_alt": "#3B4252", "surface": "#434C5E", "overlay": "#4C566A",
    "fg": "#D8DEE9", "fg_alt": "#E5E9F0", "fg_bright": "#ECEFF4",
    "teal": "#8FBCBB", "accent": "#88C0D0", "accent_alt": "#81A1C1", "accent_dim": "#5E81AC",
    "red": "#BF616A", "orange": "#D08770", "yellow": "#EBCB8B", "green": "#A3BE8C", "purple": "#B48EAD",
}


def load() -> dict[str, Gdk.RGBA]:
    values = dict(FALLBACK)
    try:
        values.update(re.findall(r"@define-color\s+(\w+)\s+([^;]+);", COLORS_CSS.read_text()))
    except OSError:
        pass
    colors = {}
    for name, value in values.items():
        rgba = Gdk.RGBA()
        if rgba.parse(value.strip()):
            colors[name] = rgba
    return colors


def alpha(rgba: Gdk.RGBA, a: float) -> Gdk.RGBA:
    out = rgba.copy()
    out.alpha = rgba.alpha * max(0.0, min(1.0, a))
    return out
