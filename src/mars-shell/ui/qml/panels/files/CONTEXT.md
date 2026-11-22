# panels/files: the browser shared by the file picker (and later the explorer)

Contract: `core/INTERFACE.md` section 3.1l `files`. The picker window itself is `picker/`.

- `FileBrowser.folder` "" is Recents (`files.recent/FILTER`); any other value is a path and
  follows `files.place/PATH` and `files.folder/ORDER/HIDDEN/FILTER/PATH`. A search replaces
  the listing with `files.search/FILTER/PATH/QUERY` (PATH: the folder, Home from Recents),
  sent 150 ms after the last key; nothing is followed while the browser isn't made, so a
  closed picker costs core nothing.
- Row ids: a folder's rows are keyed by name, Recents and search rows by path (`rowId`).
  Recents and search may end with a status row `{id: ""}` (`partial`: a drive was too slow;
  `capped`: the walk stopped early). `fileCount` leaves it out; it is never chosen, drawn or
  walked by the keys, and `endNote` words it under the view.
- Core always sends Pinned, even empty (its drop hint needs it); save and folder modes start
  with a Recent section, the folders picks were last answered in. The ui adds no sections.
- The columns view follows one `files.folder` topic per crumb. The current folder's column
  uses the same topic name as the list view, so the hub shares it and row indices match the
  browser's `rows`. Columns are kept in a ListModel synced by common prefix, so opening a
  folder adds or drops columns at the end and never rebuilds the ones before it. Every column
  is full: one shared width (`FileBrowser.columnWidth`, per picker session) unless its
  `ColumnGrip` gave it its own; Alt-drag sets the shared width, a double-click fits the longest
  name through `ColumnFit` (C++, measures only then). The strip and the preview after the
  deepest column scroll sideways in one Flickable whose contentX follows `GLIDE`: a new
  column or preview scrolls the end into view, otherwise only a hidden focused column moves it.
- One click picks in columns: a folder opens as the next column with focus held in the
  clicked column (`held`), a file goes to its column and is chosen. Up/Down move in the
  focused column (opening folders as they pass), Right enters the newest column, Left goes
  back. Double-click opens files only. `FolderView.key()` is how a view takes keys first.
- Rows are chosen by path (`chosen`), the keyboard cursor by index, both held by `RowChoice`
  (C++). A row chosen from outside the shown folder (Just now) is kept by `chooseRow`, so the
  preview and accept still see it. `FileLook` asks `files.details`/`files.peek`/`files.page` once
  for the previewed or quick-looked file; both panes read it (`pictured` swaps a PDF's
  first page in as its picture). Non-matching rows stay
  listed, dimmed, and can't be activated. The chosen tint is the neutral `selected`.
- Space (and the menu's Preview) opens `QuickLook`, a `Lightbox` over the output with the
  first chosen file large, its name, kind, size and dimensions; Space, Escape, a click or
  focus moving to a window that isn't the shell's (`FocusAway`) closes it. It grows from the
  centre, not from the row: the picker is an ordinary window, and Wayland never tells a client
  where its window sits, so a row's place on the output can't be known. It reads `showing`,
  not `isOpen`, so the content stays put while it fades out. The preview pane stays; it shows one file, a fan of several, or a hint.
- Place glyphs are words from core (`Tokens.placeGlyph`); timestamps are ms (`Format.modified`,
  `Format.dayGroup`, `Format.since`).
- The Just now strip shows the `fresh` rows of `files.recent/FILTER` above an open-mode list
  or grid; it is the same topic Recents uses.

## picker/

- `Picker` is an `AppWindow` with `cardOnly` (BUILD-SPEC 1.6 in short): it maps at the browser's
  size (the prompt row's `width`/`height`, clamped to `pickerMin` and 90% of the focused output)
  plus `shadowRoom`, sets min/max once before mapping, and never changes its own size. It maps as
  "File Picker" (the window rule matches that) and takes the request's title once it first has
  focus. Hyprland applies a commit only when its buffer is ready, so a title set after the first
  frame can still land before the map and the rule misses (seen: tiled at 1580x920). Hyprland
  sizes the first configure from rules that match before the map; `initial_title` is empty then,
  so the rule also needs a `title` match for float, or the client gets a tiled size.
- Main opens the slot with the first `files.pick` row of `prompts` whenever the slot holds no
  picker; the slot lets go at once (`releaseMs: 0`), so a queued pick gets a new window at its
  own size, never the last one's remembered size. The picker closes when its row is gone
  (answered, cancelled, or the portal's `pick_cancel`); a window closed any other way cancels, and so does focus moving to a window that isn't the shell's
  (another window clicked, a workspace switched: `FocusAway`).
  Every answer and cancel carries the folder it ended in and the browser's size, which core
  remembers per app. A refused save shows in the save box's note line; other refusals in the
  browser's error line.
- Save mode grows the card, not the window: the Glass's size switches between the save box and
  the browser, its springs (`fitFeel`: `FIT` out, `LEAVE` back) draw it held at the top centre,
  and only while `folding` (`fitsContent` is on just for the grow or collapse; at rest the card
  is the window's size, so a hand resize never makes it chase),
  and the browser, laid out at full size from the first frame, fades in under it. The name
  field sits above everything that changes, so it never moves; the Folder row is the box's last
  line, so fading it out moves nothing.
- One footer for every mode, at the drawn card's bottom edge: in save mode it rides the card's
  springs. The Shift+Delete confirm replaces its buttons; Escape takes it back first.
