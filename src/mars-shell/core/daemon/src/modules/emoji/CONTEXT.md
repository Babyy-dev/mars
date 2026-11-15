# emoji

Facts the code can't show. The spec is today's `emoji/` (data.py, grid.py's sections() and
frequent(), kitchen.py, place.py) and the Inbox composer's compose.py (emoji_matching); goldens
in `core/goldens/make_emoji.py` and `make_emoji_place.py`, run over the repo's real data files.

## Files

- `~/.local/share/mars/data/emoji.tsv` and `kaomoji.tsv` are stowed from the repo. A `#` line
  in kaomoji.tsv is a comment.
- What's remembered, `$XDG_STATE_HOME/mars/emoji.json`, is written by the Python picker and the
  Inbox, and by core's `emoji.use` (a use counted, 20 kept per emoji, saved whole through a
  `.tmp`); core reads it again whenever it changes (inotify on its folder). The folder
  is made if missing, as the picker's first save would: a dev or test core's scratch state dir
  starts empty, so it sees no frecency unless one is copied there.
- The Emoji Kitchen list, `$XDG_CACHE_HOME/mars/emoji-kitchen-v2.tsv` (~11 MB; one line per
  emoji, `emoji TAB partner=path partner=path ...`). With no file, a core that may act runs
  `mars-emoji-data --update-kitchen` (the dotfiles' standalone script, on PATH; ~100 MB of JSON
  boiled down, renamed into place, which the folder watch sees) as the Kitchen tab opens, as
  kitchen.py's ensure_kitchen did, and says so meanwhile; an observing core, or a fetch that
  failed, says it couldn't get the list.
- Downloaded stickers go beside it in `emoji-kitchen/` (kitchen.py's KITCHEN_CACHE), named by
  their gstatic path with `/` as `_`.

## Python's rules copied

- The Kitchen list drops the U+FE0F variation selectors, so it is looked up with them removed.
- An older `emoji.json` has a `recent` list instead of `uses`: each counts as one use, a minute
  apart going back from now. Values Python would choke on are skipped; a file Python fails to
  read at all counts as nothing remembered (the golden marks those `raised`).
- Frecency halves every 3 days, and 20 uses per emoji are kept. Python's `sum()` is a
  compensated sum since 3.12; `py::sum` copies it so results are bit-equal.
- Frequently Used sorts by frecency, then by the glyph, both descending (Python's reverse sort).
- Search scores each term: a whole name word 0, a whole tag word 1, a name word's start 2, a
  tag word's start 3, anywhere 6, no match drops the emoji; plus the number of name words, so
  shorter names come first. The subgroup counts as tags.
- The composer's `:word` suggestions rank by that score less up to 4 for frecency, then the
  shorter name, then the data's order; 30 are offered. `_` in the word is a space.

## The mix flag (a decision)

`emoji.table` rows carry `mix`: whether the emoji has Kitchen mixes (the ⌃K hint). Core reads
only the list's first fields at start and when the file changes, not the 11 MB. The Python
offers every emoji until the Kitchen tab has loaded the list in that opening; core knows sooner
and offers ⌃K only where it leads somewhere. With no list, every emoji is
offered, as the Python does.

## The Kitchen list in memory

Read whole only while the picker shows (the Kitchen tab, or someone following an
`emoji.mixes/GLYPH` topic) and dropped when the picker closes (kitchen.py's drop_kitchen). One
that finishes loading after the picker closed is dropped at once, but the mixes topics followed
meanwhile still get their rows.

## Stickers

`emoji.sticker` downloads with `curl`, so core needs no TLS stack of its own, six at a time (the
Python's ThreadPoolExecutor(6)), into a `.tmp` beside the file that is renamed in when whole.
Only a sticker listed in an open `emoji.mixes` topic is fetched: the id goes into a URL and a
file name, so nothing else is accepted. curl dies with core (parent-death signal). It writes
and reaches the network, so it acts: observe mode refuses it. A test core may point the URL at
files with `MARS_CORE_KITCHEN_IMG` (a template with `{}` for the id).

## Where the picker opens (place.rs)

Hyprland is asked read-only `j/` queries: monitors, `marscaret` (from the mars-caret plugin;
an answer that isn't JSON means the plugin isn't there), activewindow, and cursorpos only when
no caret is known. The picker goes under the text caret (above it if there's no room below),
else under the pointer when it's over the focused window, else centred on that window; always
at least 10 px inside the screen and 8 px from the caret. The first emoji column sits 24 px in,
so the picker is shifted left by that to put it under the caret. `typed: false` (a click
asked) places from the pointer wherever it is and asks no caret. The answer's `origin` is the
point inside the picker nearest the caret or pointer, which it grows out of. Positions are cut
toward zero as Python's `int()` does. The Python falls back to running `hyprctl` when the socket
fails; core doesn't (the same Hyprland answers both or neither). Hyprland is asked on a task of
its own so the module goes on meanwhile.

## Typing and copying (output.rs)

`emoji.type {text}` (sent once the picker has gone) first offers the text to the mars-caret
plugin on `$XDG_RUNTIME_DIR/mars-caret.sock`: write it, shut the write side, read one answer;
"ok" means it committed it into the focused field (2 s at most). Otherwise `wtype -- TEXT`, no
sooner than 110 ms after the ask (panel.py's TYPE_DELAY_MS and its 50 ms margin; the leave
animation the Python also waited is the ui's, done before it asks). `emoji.copy {text}` is
`wl-copy -- TEXT`. Both answer once done, from a task of their own.

`emoji.tone {glyph, tone}` is grid.py's pick_tone: 1-5 kept in `emoji.json`, 0 forgets it.
`emoji.paste_sticker {id, copy?}` is kitchen.py's paste_sticker: the PNG (downloaded first if
needed) goes to `wl-copy --type image/png` on stdin, then, unless `copy`, Ctrl+V with wtype
110 ms after the ask. The ui sends it as the picker closes, so a sticker of the mixes topic
closed last still counts as listed.

## Not built

`emoji.build_data` (building emoji.tsv is `mars-emoji-data --build-data` by hand):
`denied` in observe mode, `unavailable` otherwise.
