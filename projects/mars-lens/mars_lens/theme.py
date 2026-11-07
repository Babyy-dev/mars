"""Colors from mars-theme's colors.css, as CSS text (for widgets) and Gdk.RGBA (for drawing)."""

import re

from gi.repository import Gdk

from .config import COLORS_CSS

# Used only if colors.css is missing (mars-theme never ran).
FALLBACK = {
    "bg": "#2E3440",
    "fg": "#D8DEE9",
    "accent": "#88C0D0",
    "red": "#BF616A",
    "border_glow": "rgba(64, 255, 169, 0.682)",
}


def load() -> tuple[str, dict[str, Gdk.RGBA]]:
    try:
        css = COLORS_CSS.read_text()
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
