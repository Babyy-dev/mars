"""The picker's sizes and its own CSS. The card, the search field and the text roles are
the shared ones (mars_shell/shared); what's here is the grid, the tabs and the tone strip."""

from mars_shell.shared.tokens import (CONTROL, DIVIDER, FONT_MONO, HAIRLINE_ALPHA, HOVER, INNER,
                                      SELECTED)

COLS = 9
CELL = 40            # px, square: one emoji line is this tall
HEADER = 26          # px, section header line
KAO_COLS = 3
KAO_H = 38           # px, a line of kaomoji
ROW_H = {"header": HEADER, "emoji": CELL, "mix": CELL, "kao": KAO_H}
LIST_HEIGHT = 300    # ~7 lines
PAD = 10             # the card's padding: its corners nest the search field's and the tabs'
# The picker's size, for placing it before it's drawn: list + search (38) + status (26) +
# tabs (35) + padding and border. Measuring it instead would make the ListView build every
# row up front (~250ms).
POP_W = COLS * CELL + 2 * PAD + 2
POP_H = LIST_HEIGHT + 38 + 26 + 35 + 2 * PAD + 2
PAD_L, PAD_T = 32, 24  # transparent room around the card for its shadow (its CSS margin)

CSS = f"""
.main {{ padding: {PAD}px; margin: {PAD_T}px {PAD_L}px 60px {PAD_L}px; }}  /* a shared .glass */
.main.warm {{ backdrop-filter: none; box-shadow: none; }}  /* see EmojiPanel.on_preload */

entry.search-field {{ margin: 0 0 6px; border-radius: {INNER}px; }}  /* nests in the card's corner */

listview, listview > row {{ background: transparent; padding: 0; margin: 0; outline: none; }}
listview > row:hover, listview > row:selected {{ background: transparent; }}

/* section headers: the shared .header look, at the fixed height the scrolling math uses */
.header {{ min-height: {HEADER}px; padding: 0 6px; margin: 0; }}
.sticky {{ background-color: alpha(@bg, 0.94); border-radius: {CONTROL}px; }}  /* shown once scrolled */

.cell, .tones label {{
  font-family: 'Noto Color Emoji'; font-size: 25px;
  min-width: {CELL}px; min-height: {CELL}px; border-radius: {CONTROL}px;
}}
.kao {{ font-size: 13px; min-height: {KAO_H}px; border-radius: {CONTROL}px; padding: 0 4px; }}
.mix {{ border-radius: {CONTROL}px; padding: 3px; }}
.cell, .kao, .mix, .tones label {{ transition: background-color 100ms ease; }}
.cell:hover, .kao:hover, .mix:hover, .tones label:hover {{ background-color: alpha(@fg, {HOVER * 1.6:.2f}); }}
/* the chosen one: the same soft tint as a chosen row anywhere else */
.cell.sel, .kao.sel, .mix.sel, .tones label.sel {{ background-color: alpha(@fg, {SELECTED + 0.04:.2f}); }}

/* skin tone strip, over the emoji it's for: a small card of its own */
.tones {{
  background-color: alpha(@bg, 0.98);
  border: 1px solid alpha(@fg, {HAIRLINE_ALPHA}); border-radius: {INNER}px;
  box-shadow: 0 6px 18px alpha(black, 0.45);
  padding: 4px;
}}

.status {{ min-height: 24px; padding: 0 6px; margin-top: 2px; }}
.status .tray {{ font-family: 'Noto Color Emoji', sans-serif; font-size: 16px; }}

.tabs {{ border-top: 1px solid alpha(@fg, {DIVIDER}); padding-top: 4px; }}
.tabs button {{
  background: transparent; border: none; box-shadow: none; outline: none;
  min-height: 30px; min-width: 0; padding: 0; border-radius: {INNER}px;
  transition: background-color 150ms ease;
}}
.tabs button label {{ font-family: 'Noto Color Emoji', {FONT_MONO}; font-size: 16px; }}
.tabs button.sym label {{ font-family: {FONT_MONO}; font-size: 17px; }}
.tabs button.kao-tab label {{ font-family: 'Noto Sans CJK JP', sans-serif; font-size: 15px; font-weight: 600; }}
.tabs button:not(.active) label {{ filter: grayscale(1) opacity(0.5); }}
.tabs button:hover  {{ background-color: alpha(@fg, {HOVER:.2f}); }}
.tabs button.active {{ background-color: alpha(@fg, {SELECTED:.2f}); }}

/* our own scroll indicator, drawn over the sticky header; shown while scrolling */
scrollbar {{ background: transparent; border: none; opacity: 0; transition: opacity 400ms ease; }}
scrollbar.visible, scrollbar:hover {{ opacity: 1; transition: opacity 120ms ease; }}
scrollbar slider {{ min-width: 3px; min-height: 24px; margin: 2px 1px; border: none;
  background-color: alpha(@fg, 0.3); border-radius: 99px; transition: min-width 120ms ease; }}
scrollbar:hover slider {{ min-width: 6px; }}
"""
