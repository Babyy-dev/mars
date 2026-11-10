"""The Bluetooth panel's sizes, glyphs and own CSS (the rest is shared/theme.py)."""

WIDTH = 340
LIST_MAX = 560          # px of devices before the lists scroll

GLYPH_ON, GLYPH_OFF, GLYPH_CONNECTED = "\U000F00AF", "\U000F00B2", "\U000F00B1"
GLYPH_BACK, GLYPH_INFO = "\U000F0141", "\U000F02FD"
GLYPH_DEVICE = "\U000F00AF"  # one we can't place
# Device1.Icon -> its glyph
GLYPHS = {
    "audio-headphones": "\U000F02CB", "audio-headset": "\U000F02CE", "audio-card": "\U000F04C3",
    "phone": "\U000F011C", "modem": "\U000F011C", "computer": "\U000F0322",
    "input-keyboard": "\U000F030C", "input-mouse": "\U000F037D", "input-tablet": "\U000F04F7",
    "input-gaming": "\U000F0297", "printer": "\U000F042A", "camera-photo": "\U000F0100",
    "camera-video": "\U000F0100", "video-display": "\U000F0379", "multimedia-player": "\U000F04C3",
}
# a battery lying down, by level: empty, a quarter, half, three quarters, full
BATTERY = ["", "", "", "", ""]


def glyph(icon: str | None) -> str:
    return GLYPHS.get(icon or "", GLYPH_DEVICE)


def battery(percent: int) -> str:
    """'<glyph> 80%' for a row's value."""
    return f"{BATTERY[min(4, (percent + 12) // 25)]}  {percent}%"


CSS = """
.main { padding: 10px; }  /* a shared .glass; rows, fields, buttons, switches are shared */

/* a list's header carries the discovery spinner at its right */
.headerbox { margin: 14px 10px 6px; min-height: 24px; }
.headerbox .header { margin: 0; }
spinner { min-width: 14px; min-height: 14px; color: alpha(@fg, 0.55); }
.headerbox spinner { margin-right: 5px; }
.row spinner { margin-left: 8px; }

/* a pairing's code, opened under its device's row (in line with its name) */
.ask { padding: 0 10px 10px 48px; }
.code { letter-spacing: 3px; margin: 2px 0 4px; }
.ask .buttons { margin-top: 8px; }

/* no Bluetooth: the shared empty state, and why under it */
.unavailable .empty { padding-bottom: 8px; }
.unavailable .footer { margin-bottom: 14px; }
"""
