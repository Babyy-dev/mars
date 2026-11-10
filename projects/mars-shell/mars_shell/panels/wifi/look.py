"""The Wi-Fi panel's sizes, glyphs and own CSS (the rest is shared/theme.py)."""

WIDTH = 340
LIST_MAX = 330          # px of networks before the list scrolls
LINK_MS = 2000          # signal and bitrate refresh while open
HIDDEN_NOTE = "For a network that doesn't show its name. It's saved as hidden, so it joins again by itself."

SIGNAL = ["\U000F092F", "\U000F091F", "\U000F0922", "\U000F0925", "\U000F0928"]  # 0-4 bars
GLYPH_OFF, GLYPH_LOCK, GLYPH_CHECK = "\U000F092E", "\U000F033E", "\U000F012C"
GLYPH_BACK, GLYPH_REFRESH = "\U000F0141", "\U000F0450"
GLYPH_HOTSPOT, GLYPH_DEVICE, GLYPH_LAPTOP = "\U000F0003", "\U000F011C", "\U000F0322"
GLYPH_EYE, GLYPH_EYE_OFF = "\U000F0208", "\U000F0209"

CSS = """
.main { padding: 10px; }  /* a shared .glass; rows, fields, buttons, switches are shared */
.lock { font-size: 12px; color: alpha(@fg, 0.45); margin-left: 8px; }

/* the list's header (shared .headerbox) carries the scan spinner at its right */

/* the password a join asks for, opened under its network's row (in line with its name) */
.ask { padding: 2px 10px 10px 48px; }
.stacked { margin-bottom: 8px; }

/* the hotspot page: editing its name and password, and its QR code (dark on white, or
   cameras won't read it) */
.hsedit { margin-top: 10px; }
.qrbox { background-color: white; border-radius: 14px; padding: 8px; margin-top: 12px; }
"""
