# qml/emoji

`src/mars-legacy/mars_shell/panels/emoji/` is the spec.

- Core searches and sections (`emoji.query` -> `emoji.results`), knows every emoji
  (`emoji.table`) and kaomoji, places the picker (`emoji.place`), types or copies the pick after
  the picker has gone (`emoji.type`, `emoji.copy`), counts uses and keeps tones. The ui draws the
  grid and keeps the selection.
- A cell's emoji is 25 px in GTK (`cellEmojiSize`, times `Tokens.emojiScale`); the picker keeps
  10 px from the screen's edge (place.py).
- The picker shows only once `emoji.place` has answered (`Popover.placing`), as place.py placed
  it before the window was presented; no answer within `appearWaitMs` and it opens in the middle.
- The table and kaomoji names stay subscribed for the slot's life, and the grid built last stays
  after close: a reopen whose results match what was shown (the usual "all" tab) only moves the
  selection and scroll back to the top, with no grid made again. Before, every open subscribed
  the table again (~1,900 rows, ~220 KB) and rebuilt the grid up to three times as the results
  and the table's signals arrived, each time making every visible cell anew: the first frame came
  ~150-230 ms after the key and the grid reloaded under the entrance. Now ~30 ms (offscreen rig,
  12 opens, load ~40). A changed table or a picked tone builds it once more.
- A sticker cell shows the PNG named by `emoji.mixes/GLYPH`'s `path`; a cell drawn without one
  asks `emoji.sticker {id}` once per opening, as grid.py fetched a cell's picture at bind time.
- The picker goes on the monitor `emoji.place` names (place.py's set_monitor), except in a dev
  ui pinned to its own output.
- The slot is warm and keeps its window. Once the window is kept, the picker opens itself once, nearly
  transparent, without the keyboard or clicks (`priming`), so the glyph cache is filled, then closes.
  It stays primed until it has gone: dropping it before the close played the whole picker's leave
  on screen at every shell start.
  Its compositor blur stays off meanwhile: the blur ignores the card's opacity and would flash the
  panel's shape on every shell start.
  First open measured 285 ms -> 75 ms (headless), later opens 50-75 ms.
- While `EmojiAsk.asking` (a button in the ui asked), a picked emoji is handed back after the
  picker has gone instead of typed; kaomoji and stickers end the ask with nothing, and so does
  any close.

