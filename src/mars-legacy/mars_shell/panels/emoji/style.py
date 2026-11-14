"""The picker's sizes and its own CSS. The card, the search field and the text roles are
the shared ones (mars_shell/shared); what's here is the grid, the tabs and the tone strip."""

from mars_shell.shared.tokens import (BODY, CONTROL, DIVIDER, FONT_MONO, GLYPH, HOVER_BARE, INNER, PAD,
                                      SELECTED, SHADOW_ROOM, STATE_MS)

COLS = 9
CELL = 40            # px, square: one emoji line is this tall
HEADER = 26          # px, section header line
KAO_COLS = 3
KAO_H = 38           # px, a line of kaomoji
ROW_H = {"header": HEADER, "emoji": CELL, "mix": CELL, "kao": KAO_H}
LIST_HEIGHT = 300    # ~7 lines
# The card's padding is the shared PAD (.glass.padded): its corners nest the search
# field's and the tabs'. The picker's size, for placing it before it's drawn: list +
# search (38) + status (26) + tabs (35) + padding and border. Measuring it instead would
# make the ListView build every row up front (~250ms).
POP_W = COLS * CELL + 2 * PAD + 2
POP_H = LIST_HEIGHT + 38 + 26 + 35 + 2 * PAD + 2
# Transparent room around the card for its shadow (its CSS margin): this window is the
# card's own size, so it leaves what the shadow reaches
PAD_L, PAD_T, PAD_B = SHADOW_ROOM

CSS = f"""
.main {{ margin: {PAD_T}px {PAD_L}px {PAD_B}px {PAD_L}px; }}  /* a shared .glass.padded */
.main.warm {{ backdrop-filter: none; box-shadow: none; }}  /* see EmojiPanel.on_preload */

entry.search-field {{ margin: 0 0 6px; border-radius: {INNER}px; }}  /* nests in the card's corner */

listview, listview > row {{ background: transparent; padding: 0; margin: 0; outline: none; }}
listview > row:hover, listview > row:selected {{ background: transparent; }}

/* section headers: the shared .header look, at the fixed height the scrolling math uses */
.header {{ min-height: {HEADER}px; padding: 0 6px; margin: 0; }}
/* shown once scrolled. Nearly opaque, more than the glass: it lies over sharp, colorful
   emoji (no blur under it, as the card has), which would show through as smudges */
.sticky {{ background-color: alpha(@bg, 0.94); border-radius: {CONTROL}px; }}

.cell, .tones label {{
  font-family: 'Noto Color Emoji'; font-size: 25px;
  min-width: {CELL}px; min-height: {CELL}px; border-radius: {CONTROL}px;
}}
.kao {{ font-size: {BODY}px; min-height: {KAO_H}px; border-radius: {CONTROL}px; padding: 0 4px; }}
.mix {{ border-radius: {CONTROL}px; padding: 3px; }}
.cell, .kao, .mix, .tones label {{ transition: background-color {STATE_MS}ms ease; }}
.cell:hover, .kao:hover, .mix:hover, .tones label:hover {{ background-color: alpha(@fg, {HOVER_BARE}); }}
/* the chosen one: the same soft tint as a chosen row anywhere else */
.cell.sel, .kao.sel, .mix.sel, .tones label.sel {{ background-color: alpha(@fg, {SELECTED}); }}

/* skin tone strip, over the emoji it's for: a small card of its own (a shared .glass.packed),
   nested in the card's corners. Nearly opaque: it covers emoji, which the glass's blur
   (of what's behind the window) can't hide */
.tones {{ background-color: alpha(@bg, 0.98); border-radius: {INNER}px; padding: 4px; }}

.status {{ min-height: 24px; padding: 0 6px; margin-top: 2px; }}
.status .tray {{ font-family: 'Noto Color Emoji', sans-serif; font-size: {GLYPH}px; }}

.tabs {{ border-top: 1px solid alpha(@fg, {DIVIDER}); padding-top: 4px; }}
.tabs button {{ min-height: 30px; border-radius: {INNER}px; }}  /* a shared button.bare */
.tabs button label {{ font-family: 'Noto Color Emoji', {FONT_MONO}; font-size: {GLYPH}px; }}
.tabs button.sym label {{ font-family: {FONT_MONO}; font-size: 17px; }}
.tabs button.kao-tab label {{ font-family: 'Noto Sans CJK JP', sans-serif; font-size: 15px; font-weight: 600; }}
.tabs button:not(.active) label {{ filter: grayscale(1) opacity(0.5); }}
.tabs button:hover  {{ background-color: alpha(@fg, {HOVER_BARE}); }}
.tabs button.active {{ background-color: alpha(@fg, {SELECTED}); }}

/* our own scroll indicator, drawn over the sticky header; shown while scrolling (grid.py
   flashes .visible). The slider's look is the shared one. */
scrollbar {{ border: none; opacity: 0; transition: opacity {STATE_MS}ms ease; }}
scrollbar.visible, scrollbar:hover {{ opacity: 1; }}
scrollbar slider {{ min-height: 24px; margin: 2px 1px; border: none; transition: min-width {STATE_MS}ms ease; }}
scrollbar:hover slider {{ min-width: 6px; }}
"""
