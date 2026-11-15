"""The status glyphs (Nerd Font code points) more than one place shows: the bar's icons
and the launcher's rows for the same things. No GTK."""

GLYPHS_VOLUME = ("", "", "")  # low, mid, high
GLYPH_MUTED = ""
GLYPH_WIFI = ("\U000F092F", "\U000F091F", "\U000F0922", "\U000F0925", "\U000F0928")  # 0-4 bars
GLYPH_WIFI_OFF = "\U000F092E"
GLYPH_WIFI_WAIT = "\U000F092B"   # wifi with a question mark: joining
GLYPH_HOTSPOT = "\U000F0003"     # access point: sharing the connection
GLYPH_BT, GLYPH_BT_OFF, GLYPH_BT_ON = "", "\U000F00B2", "\U000F00B1"  # on / off / connected
GLYPH_BRIGHTNESS = "\U000F00DF"
GLYPH_NIGHT = "\U000F0594"       # night light
GLYPH_DND = "\U000F009B"         # a bell, struck through: Do Not Disturb
GLYPH_VPN = "\U000F0582"         # a shield
GLYPH_MIC, GLYPH_MIC_OFF = "\U000F036C", "\U000F036D"
GLYPH_PLAY, GLYPH_PAUSE = "\U000F040A", "\U000F03E4"
GLYPH_NEXT, GLYPH_PREVIOUS = "\U000F04AD", "\U000F04AE"
GLYPH_SETTINGS = "\U000F0493"    # a cog: a panel
GLYPH_CHECK = "\U000F012C"      # a tick: the choice that stands (a menu's, a row's)
GLYPH_SEEN = "\U000F06D0"      # an open eye: how many have seen it (a channel post's views)
GLYPH_LAPTOP = "\U000F0322"     # a laptop: the lid
