"""The Sound panel's sizes, glyphs and own CSS (the rest is shared/theme.py)."""

WIDTH = 340
APPS_MAX = 260          # px of playing apps before they scroll
APP_ICON = 22           # px, an app's icon in its row
SETTINGS = ("pavucontrol",)  # "Sound Settings…" (packages.txt)

# Material Design glyphs (the GeistMono Nerd Font)
VOLUME = ["\U000F057F", "\U000F0580", "\U000F057E"]  # low, medium, high
VOLUME_OFF = "\U000F075F"
MIC, MIC_OFF = "\U000F036C", "\U000F036D"
GLYPH_CHECK = "\U000F012C"
DEVICE = {
    "speaker": "\U000F04C3", "headphones": "\U000F02CB", "headset": "\U000F02CE",
    "hdmi": "\U000F0379", "bluetooth": "\U000F00B0", "usb": "\U000F0553", "mic": MIC,
    "app": "\U000F075A",  # a music note, for an app with no icon
}


def volume_glyph(volume: float, muted: bool) -> str:
    if muted or volume <= 0.005:
        return VOLUME_OFF
    return VOLUME[0 if volume < 0.34 else 1 if volume < 0.67 else 2]


def percent(volume: float) -> str:
    return f"{round(volume * 100)}%"


CSS = """
.main { padding: 10px; }  /* a shared .glass; rows, groups, sliders are shared */

/* a level: the mute badge, the slider, the number; the slider sits in the row's middle
   (the shared one has room above for marks, which these don't have) */
.level scale { padding: 0 6px 0 4px; }
.level .value { min-width: 38px; margin-left: 2px; }
.lead.badge.toggle:hover { background-color: alpha(@fg, 0.2); }
.lead.badge.toggle.on:hover { background-color: shade(@accent, 1.08); }

/* a playing app: its icon, its name and level over its slider */
.app { padding-top: 7px; padding-bottom: 6px; }
.app .lead image { color: alpha(@fg, 0.75); }
.app scale { padding: 2px 6px 0 0; }
.app .value { margin-left: 8px; }
"""
