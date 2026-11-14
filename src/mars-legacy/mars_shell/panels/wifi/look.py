"""The Wi-Fi panel's sizes, glyphs and own CSS (the rest is shared/theme.py)."""

from mars_shell.shared.glyphs import GLYPH_CHECK  # noqa: F401 (a known network's tick; the panel takes it from here)
from mars_shell.shared.tokens import HEADLINE, INNER, SECONDARY_ALPHA, TITLE

QR_PAD = 14            # px around the small QR code (its quiet zone)
QR_BIG = 3             # the full-screen one, this many times as big

WIDTH = 340
LIST_MAX = 330          # px of networks before the list scrolls
HOTSPOT_MAX = 820       # px of the hotspot page before it scrolls
LINK_MS = 2000          # signal and bitrate refresh on the pages that show the numbers
LINK_MAIN_MS = 6000     # on the main page, where they are a glyph and a word
HIDDEN_NOTE = "For a network that doesn't show its name. It's saved as hidden, so it joins again by itself."

SIGNAL = ["\U000F092F", "\U000F091F", "\U000F0922", "\U000F0925", "\U000F0928"]  # 0-4 bars
GLYPH_OFF, GLYPH_LOCK = "\U000F092E", "\U000F033E"
GLYPH_REFRESH = "\U000F0450"
GLYPH_HOTSPOT, GLYPH_DEVICE, GLYPH_LAPTOP = "\U000F0003", "\U000F011C", "\U000F0322"
GLYPH_EYE, GLYPH_EYE_OFF = "\U000F0208", "\U000F0209"
GLYPH_QR = "\U000F0432"  # an unused guest pass: its QR code

# The card is a shared .glass.padded; rows, fields, buttons, switches, the sub-pages and the
# password a join asks for (.ask, under its network's row) are shared too.
CSS = f"""
.lock {{ margin-left: 8px; }}  /* a shared .minor glyph, after a network's name */
.stacked {{ margin-bottom: 8px; }}

/* the hotspot page's QR code (qr.py) in the theme's two colors. Cameras want dark on
   light: the palette is dark, so that's @bg on @fg. The big one (shown full screen,
   shared/lightbox.py) is QR_BIG times the small one, padding and corners too,
   so the small one grows into it without changing shape. */
.qrtile {{ background-color: @fg; border-radius: {INNER}px; padding: {QR_PAD}px; }}
.qrtile .qr {{ color: @bg; }}
.qrtile.big {{ border-radius: {INNER * QR_BIG}px; padding: {QR_PAD * QR_BIG}px; }}
.qrcaption {{ margin-top: 8px; }}
.qrname {{ font-size: {HEADLINE}px; font-weight: 600; }}
.qrpass {{ font-size: {TITLE}px; color: alpha(@fg, {SECONDARY_ALPHA}); margin-top: 4px; }}
"""
