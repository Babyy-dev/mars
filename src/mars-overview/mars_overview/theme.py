"""Colors from mars-theme's colors.css, as CSS text (for widgets) and Gdk.RGBA (for drawing).
(Same as mars-lens's; kept separate so each project stands alone.)"""

import re

from gi.repository import Gdk

from .config import COLORS_CSS

# Used only if colors.css is missing (mars-theme never ran).
FALLBACK = {
    "bg": "#2E3440", "bg_alt": "#3B4252", "surface": "#434C5E", "overlay": "#4C566A",
    "fg": "#D8DEE9", "fg_alt": "#E5E9F0", "fg_bright": "#ECEFF4",
    "teal": "#8FBCBB", "accent": "#88C0D0", "accent_alt": "#81A1C1", "accent_dim": "#5E81AC",
    "red": "#BF616A", "orange": "#D08770", "yellow": "#EBCB8B", "green": "#A3BE8C", "purple": "#B48EAD",
    "border_glow": "rgba(136, 192, 208, 0.682)",
}


def load() -> tuple[str, dict[str, Gdk.RGBA]]:
    try:
        with open(COLORS_CSS) as f:
            css = f.read()
    except OSError:
        css = "".join(f"@define-color {k} {v};\n" for k, v in FALLBACK.items())
    values = dict(FALLBACK)
    values.update(re.findall(r"@define-color\s+(\w+)\s+([^;]+);", css))
    colors = {}
    for name, value in values.items():
        rgba = Gdk.RGBA()
        if rgba.parse(value.strip()):
            colors[name] = rgba
    return css, colors


def alpha(rgba: Gdk.RGBA, a: float) -> Gdk.RGBA:
    out = rgba.copy()
    out.alpha = rgba.alpha * max(0.0, min(1.0, a))
    return out
