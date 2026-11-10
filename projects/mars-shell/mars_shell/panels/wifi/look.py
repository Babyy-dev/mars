"""The Wi-Fi panel's sizes, glyphs and own CSS (the rest is shared/theme.py)."""

from mars_shell.shared.tokens import INNER

WIDTH = 340
LIST_MAX = 330          # px of networks before the list scrolls
LINK_MS = 2000          # signal and bitrate refresh while open
HIDDEN_NOTE = "For a network that doesn't show its name. It's saved as hidden, so it joins again by itself."

SIGNAL = ["\U000F092F", "\U000F091F", "\U000F0922", "\U000F0925", "\U000F0928"]  # 0-4 bars
GLYPH_OFF, GLYPH_LOCK, GLYPH_CHECK = "\U000F092E", "\U000F033E", "\U000F012C"
GLYPH_REFRESH = "\U000F0450"
GLYPH_HOTSPOT, GLYPH_DEVICE, GLYPH_LAPTOP = "\U000F0003", "\U000F011C", "\U000F0322"
GLYPH_EYE, GLYPH_EYE_OFF = "\U000F0208", "\U000F0209"

# The card is a shared .glass.padded; rows, fields, buttons, switches, the sub-pages and the
# password a join asks for (.ask, under its network's row) are shared too.
CSS = f"""
.lock {{ margin-left: 8px; }}  /* a shared .minor glyph, after a network's name */
.stacked {{ margin-bottom: 8px; }}

/* the hotspot page: editing its name and password, and its QR code (qr.py) in the theme's
   two colors. Cameras want dark on light: the palette is dark, so that's @bg on @fg. */
.hsedit {{ margin-top: 10px; }}
.qrtile {{ background-color: @fg; border-radius: {INNER}px; padding: 14px; margin-top: 12px; }}
.qrtile .qr {{ color: @bg; }}
.qrcaption {{ margin-top: 8px; }}
"""
