"""The Wi-Fi panel's sizes, glyphs and own CSS (the rest is shared/theme.py)."""

WIDTH = 340
LIST_MAX = 330          # px of networks before the list scrolls
LINK_MS = 2000          # signal and bitrate refresh while open
HIDDEN_NOTE = "For a network that doesn't show its name. It's saved as hidden, so it joins again by itself."

SIGNAL = ["\U000F092F", "\U000F091F", "\U000F0922", "\U000F0925", "\U000F0928"]  # 0-4 bars
GLYPH_OFF, GLYPH_LOCK, GLYPH_CHECK = "\U000F092E", "\U000F033E", "\U000F012C"
GLYPH_BACK, GLYPH_REFRESH = "\U000F0141", "\U000F0450"

CSS = """
.main { padding: 10px; }  /* a shared .glass; rows, fields, buttons, switches are shared */
.lock { font-size: 12px; color: alpha(@fg, 0.45); margin-left: 8px; }

/* the list's header carries the scan spinner / rescan button at its right */
.headerbox { margin: 14px 10px 6px; min-height: 24px; }
.headerbox .header { margin: 0; }
spinner { min-width: 14px; min-height: 14px; margin-right: 5px; color: alpha(@fg, 0.55); }

/* the password a join asks for, opened under its network's row (in line with its name) */
.ask { padding: 2px 10px 10px 48px; }
.stacked { margin-bottom: 8px; }
"""
