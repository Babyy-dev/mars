# clipboard

Facts the code can't show. The spec is today's `panels/clipboard.py`; goldens in
`core/goldens/make_clipboard.py` (items, rows, search over made-up `cliphist list` lines) and
`make_clipboard_svg.py` (SVG thumbnail sizes against the Python's pixbuf()).

## The history

Read fresh from `cliphist -preview-width 400 list` each time the picker opens (`clipboard` in
`ui.shown`) and dropped when it closes, as clipboard.py does. A failure is shown with the
Python's own error text. Contents are never logged.

While the picker is open it stays live: an inotify watch on cliphist's folder wakes on
`CLOSE_WRITE` of `db`, which a store or delete fires once and a `list` or `decode` never
does (they close it `NOWRITE`), so the picker's own reads can't loop. A change that lands
during a read is remembered and read once that read is done, so a burst costs one more
`list`. A re-read keeps the rows on screen (no `loading`), keeps thumbnails whose ids
survive and draws only new ones. The watch and any read are dropped when the picker closes.

Children start as the Python starts them: without LD_PRELOAD (its CHILD_ENV). cliphist keeps
its history in XDG_CACHE_HOME, so a dev or test core gives it the user's
(`options::user_dir`), not its own scratch one.

A copied path's kind asks the disk whether it is a folder, as file_kind() does; everything
else about an item comes from the line alone. Paths are normalized as pathlib does (a leading
`//` kept), and `~` replaces the home prefix as a plain string prefix. `matches()` is the
search the ui's filter follows (INTERFACE 4.2), kept here only as that spec's golden.

## Thumbnails

Kept on disk in `$XDG_CACHE_HOME/mars/clipthumbs/`, named by the item's id and the first 10
hex digits of the SHA-1 of its preview; a cache hit is touched so it counts as recently shown,
and after one was made the 200 most recently shown are kept. A new one is written to a `.tmp`
and renamed in whole.

What is drawn: a copied image's bytes from `cliphist decode ID` (a read of the history), a
single copied image file, or a single video's frame at 0.5 s (the Python takes it 320 wide,
then fits it like any picture). Everything fits 320x140, never grown, at least 1 px, and is
written as PNG by `ffmpeg`. The Python decodes with GdkPixbuf: same sizes, its own pixels.

A copied SVG, which ffmpeg can't read and GdkPixbuf's loader can, is drawn by `rsvg-convert`
(librsvg, the library behind that loader; it comes with GTK) at 90 dpi, which is what
GdkPixbuf's loader uses for physical units (rsvg-convert's default is 96): first at its own
size, then again at the fitted size when that's smaller. Known differences, listed in the
golden test: an SVG with only one of width and height beside a viewBox (GdkPixbuf makes it
square, librsvg keeps the viewBox's ratio), a 3x900 one GdkPixbuf fails to scale (core makes a
1x140 thumbnail), and a natural size that isn't whole pixels (rounded down by GdkPixbuf, up by
rsvg-convert: within 1 px). A child that runs over 20 s is given up on.

## Copying and pasting

`clipboard.copy {id}` is clipboard.py's copy_item: `cliphist decode ID`, then `wl-copy [--type
MIME]` fed the bytes (an image's own type, `text/uri-list` for copied files, none for text,
which wl-copy then offers as plain text); a decode that fails copies nothing. wl-copy forks and
keeps serving on its own, so core waits only for its first process, with its stdout on
/dev/null (the server it leaves behind would hold a pipe open). `clipboard.paste {id}` copies,
then presses Ctrl+V with `wtype -M ctrl -k v -m ctrl` no sooner than 120 ms after it was asked
(PASTE_DELAY_MS: focus back on the app). The ui sends both after the picker has gone, so the
items of the last opening are kept after it closes, until the next one.

`clipboard.delete {id}` feeds the item's raw `cliphist list` line to `cliphist delete`
(clipboard.py's delete_selected) and drops the row; cliphist failing doesn't keep it, as in the
Python. `clipboard.copy {text}` (the Inbox's Copy) is spawn.py's copy(): `wl-copy -- TEXT`.

## The golden's disk

A copied path's kind asks the disk (`is_folder`), so the golden replays what the Python saw
when it recorded: a path in the golden's own tree is asked, a relative one (`file://` alone is
`.`, the working folder) is a folder, anything else is not, whatever this machine has at
`/tmp/x`.
