"""The design system's numbers, in one place: theme.py builds the shared CSS from these,
and anything drawn with cairo (the OSD, the media wave, charts) reads them too, so a
drawn card and a CSS card can't drift apart.

Colors aren't here: they're roles in ~/.config/mars/theme/colors.css (@bg, @fg, @accent,
...), rendered by mars-theme from theme/palette.toml. theme.Theme.color() reads them for
cairo.
"""

# ── type ──
# Geist for words and numbers (.num turns on its tabular figures, so a changing number
# doesn't jiggle), GeistMono for Nerd Font glyphs and code. Text falls back to the mono
# font for glyphs it lacks, so an icon inside a sentence still draws.
FONT_TEXT = "'Geist', 'GeistMono Nerd Font Propo', sans-serif"
FONT_MONO = "'GeistMono Nerd Font Propo', 'GeistMono Nerd Font', monospace"
FONT_TEXT_NAME = "Geist"                    # for Pango (cairo-drawn text)
FONT_MONO_NAME = "GeistMono Nerd Font Propo"

# sizes, px: caption < secondary < body < title < headline < display
CAPTION, SECONDARY, BODY, TITLE, HEADLINE, DISPLAY = 11, 12, 13, 14, 16, 26

# text opacity on @fg, by importance
PRIMARY_ALPHA, SECONDARY_ALPHA, TERTIARY_ALPHA = 1.0, 0.6, 0.45

# ── shape ──
# Corners nest: whatever sits near a card's corner is rounded by the card's radius minus
# the gap between them (CARD - PAD = INNER), so the curves run parallel. A pill is round.
CARD = 24      # every floating card
PAD = 10       # a card's padding when rows/tiles reach its edges
INNER = 14     # rows, groups, tiles, artwork: anything inside a card
CONTROL = 10   # fields, buttons, grid cells
SMALL = 6      # icon buttons, thumbnails' corners
PILL = 999

# ── material ──
# One glass for every floating surface: opaque enough to read anything on any wallpaper
# (no see-through panels), blurred, a hairline edge to catch the light, one soft shadow.
GLASS_ALPHA = 0.85        # @bg at this opacity
BLUR = 20                 # px, the compositor's backdrop blur
HAIRLINE_ALPHA = 0.16     # @fg at this opacity, 1 px
SHADOW = "0 12px 36px alpha(black, 0.45), 0 2px 6px alpha(black, 0.25)"
SHADOW_ROOM = 20          # px of margin a card needs around it for its shadow

# ── fills on @fg, for states ──
HOVER = 0.05      # under the pointer
FILL = 0.07       # a resting control or group (fields, settings groups)
SELECTED = 0.12   # the chosen row/cell, keyboard focus
DIVIDER = 0.10    # hairlines between rows and sections
# @accent means "on" (switches, checks, a connected badge, the caret); it never marks
# selection, so it stays meaningful.
