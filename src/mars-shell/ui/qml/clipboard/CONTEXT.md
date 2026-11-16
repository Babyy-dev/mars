# qml/clipboard

`src/mars-legacy/mars_shell/panels/clipboard.py` is the spec. Core's side: INTERFACE 3.21 and
`core/daemon/src/modules/clipboard/CONTEXT.md`.

- Core reads the history while `clipboard` is in `ui.shown` and drops it when it leaves, as
  clipboard.py did in on_hide, after its exit. So the panel stays in `ui.shown` until its card
  is gone (`Popover.seenUntilGone`): otherwise the rows would vanish while it leaves.
- The AND-of-words filter over `haystack` is the ui's (INTERFACE 4.2), done by a
  `SortFilterProxyModel` over the topic's rows so a thumbnail arriving updates one row instead
  of rebuilding the list. The list is a `ListView` (`ScrollList`): cliphist keeps up to 750
  entries and the Python built them all.
- Enter pastes: the id is kept until the card is gone, then `clipboard.paste` (core presses
  Ctrl+V no sooner than 120 ms later, focus back on the app). Shift+Enter sends
  `clipboard.copy` at once. Reopened while leaving, nothing is pasted (clipboard.py's `gone`
  checked `shown`).
- Delete removes the selected entry only while the search caret is at the end of the text, so
  Delete still edits the query.
- A thumbnail is shown at its own pixel size (core made it to fit 320x140), as GtkPicture with
  `can_shrink` off did; a row has none until core's `thumb` arrives.
- The card's top is a fifth of the screen's height plus 50 px down, as the launcher's.

## Missing from core

- `clipboard.delete {id}`: being built. The ui expects core to drop the row from
  `clipboard.items` and lower `total` on success; the selection then stays at the same index.
- A colour row's swatch as a colour Qt reads (`swatch`, `#rrggbb` or `#aarrggbb`, as the
  launcher's colour row has). Today the ui draws `color` as written, which Qt reads only for
  `#rgb` and `#rrggbb`; `#rrggbbaa` and `rgb()`/`rgba()` previews (clipboard.py parsed them
  with Gdk.RGBA) draw wrong until then.
