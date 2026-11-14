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
GLYPH, GLYPH_VACANT = 16, 30  # a glyph (.glyph); a big one standing in for nothing there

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
BLUR = 20                 # px, backdrop-filter's (20 is the least GTK passes to Hyprland)
HAIRLINE_ALPHA = 0.16     # @fg at this opacity, 1 px
SHADOW = "0 12px 36px alpha(black, 0.45), 0 2px 6px alpha(black, 0.25)"
# The room a card's shadow reaches past it, as (side, top, bottom) px: a window sized to
# its card leaves this much around it, or the shadow is cut off. A blur of b px dropped
# d px reaches b to the sides, b - d above and b + d below.
SHADOW_ROOM = (36, 24, 48)
# .glass.packed: a lighter, tighter shadow for small cards stacked close together (the
# toasts); the big one ran together into a dark slab between them
SHADOW_PACKED = "0 6px 16px alpha(black, 0.22), 0 1px 3px alpha(black, 0.16)"
SHADOW_PACKED_ROOM = (16, 10, 22)  # (side, top, bottom), as SHADOW_ROOM
# artwork lifted off its card (a cover): higher while it plays, lower paused
SHADOW_ART = "0 8px 22px alpha(black, 0.4)"
SHADOW_ART_LOW = "0 3px 8px alpha(black, 0.25)"

# A full-screen frosted backdrop behind a sheet (.scrim: the session menu, a password
# prompt): it dims the desktop and blurs it (shared.frost).
SCRIM_ALPHA = 0.28        # black at this opacity
SCRIM_BLUR = 24           # px

# ── fills on @fg, for states ──
HOVER = 0.05      # under the pointer, on a row or anything with a resting fill (add it)
HOVER_BARE = 0.08 # under the pointer, on a bare control (no resting fill: plain, pill, back)
FILL = 0.07       # a resting control or group (fields, settings groups)
SELECTED = 0.12   # the chosen row/cell, keyboard focus; a control being pressed
DIVIDER = 0.10    # hairlines between rows and sections
TRACK_ALPHA = 0.15  # the empty part of a level (a slider's trough, a battery bar, the OSD)
BADGE_ALPHA = 0.13  # a round glyph badge at rest (.lead.badge)
GLYPH_ALPHA = 0.65  # a glyph's default color (.glyph); minor glyphs use TERTIARY_ALPHA
QUIET_ALPHA = 0.3   # a big glyph standing in for nothing there (.glyph.vacant), a disabled glyph
SCROLLBAR_ALPHA = 0.35  # a scrollbar's slider
# @accent means "on" (switches, checks, a connected badge, the caret); it never marks
# selection, so it stays meaningful.

# ── time ──
SLIDE_MS = 220    # GTK's own slides (a Stack's pages, a Revealer opening): fixed eases, the
                  # one exception to springs (GTK animates them), all one length
STATE_MS = 150    # a CSS state change (a hover's tint, a color): the only CSS transitions;
                  # anything that moves moves on a spring (motion.py)
GLIDE_MS = 400    # about how long a GLIDE spring takes to settle: for a CSS state that
                  # changes along with one (a cover's shadow as its size glides)
