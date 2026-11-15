# dictate

`dictate` (INTERFACE 3.23) is the bridge's state half: the pill mars-dictate drives through the
front door (`send dictate state|level|live|learned|done|hide ...`, its indicator.py), kept as
`panels/dictate/panel.py` keeps it, minus the drawing. The springs, the caption's timing and the
bars are the ui's.

- state `dictate.pill {mode, live, message: {icon, text, role, chip, shake}?,
  learned: {heard, meant}?, armed, seq}`; `seq` counts fresh starts and messages (the ui starts
  its springs over on each).
- stream `dictate.level` 0..1: the mic's RMS over the room's learned noise floor.
- Commands from the ui: `dictate.pointer {on}` (the pointer on the pill while it takes clicks)
  and `dictate.undo_learned {heard, meant}` (the Undo chip: takes the word out of words.tsv;
  acting, so `denied` in observe mode).
- The Dictation window (window.rs): see "The window's files" below.

## Python behaviour copied

- Timers: done goes away after 0.6 s, a message after 1.9 s, a learned word's (with Undo) after
  5 s, or once the pointer leaves the pill if it is on it then. A hide drops every pending timer
  (Panel.hide), as their own checks would anyway.
- A message's timer checks that the same message is still up. Python checks the tuple's
  identity, and a canned message (muted, failed, nothing-yet) is one shared tuple however often
  it is said: so a repeat keeps the first one's timer and goes 1.9 s after the first. Canned
  messages share one key per name for that reason; every other message gets a fresh key.
- Only `state failed` shakes among the canned states; the failed Undo's message shakes too.
- "Shown" is `mode != None` here. In Python the mode outlives a hide by the exit animation
  (on_hide clears it after); every verb that reads the mode in that window also checks `shown`,
  so they answer the same, and the noise levels it might still learn then are cleared by the
  reset any reappearance starts with.
- A level while loading clears `armed`: it hears, so it is ready, whatever the state said.
- The level (panel.py:37-49): dB over the room's own noise. The floor is the 15th percentile of
  the levels heard in the last 4 s; 5 dB over it is 0, 24 dB more is 1, on a 0.8 power curve.
  The first 3 levels after a fresh start are ignored; anything under -90 dB is 0.
- Python's `min(1.0, max(0.0, x))` makes a NaN x (inf - inf) 0; the clamp keeps that order.
- A NaN level is taken as silence and not learned. Python would learn it, and its sort would
  then order the floor by chance; the goldens send no NaN for that reason.

## The window's files (window.rs, `panels/dictate/store.py`)

mars-dictate (Python, `src/mars-dictate`) reads each file again when it changes, so a write here
counts from the next dictation; core never messages it. All in `$XDG_DATA_HOME/mars-dictate`
(`~/.local/share` when unset or empty), read once at start.

- Topics `dictate.history`, `.words`, `.snippets` (lists) and `.settings` (state) are published at
  start and whenever the directory's inotify says one of the four files changed, 120 ms after the
  last event (ours too: a write publishes at once, the event then changes nothing).
- `settings.json`: only the eight keys of `mars_dictate/settings.py` with the kind of their
  default count; the topic shows defaults for the rest. A write keeps keys it doesn't know
  (Python dropped them) and fills in the defaults, as Python did. An `unload_after` of `5.0` is
  accepted as 5.
- `words.tsv`, `snippets.tsv`: tables of store.rs `Table` (comments kept, a key met again keeps
  its first place and takes the later value, rewritten sorted through a temporary file). Words
  are listed by what is meant; their ids are lowercase `heard`; a lowercase clash lists the
  later one only (Python listed both). Snippet ids are the phrase as words only (regex `[\w']+`,
  lowercase), text has real newlines in the topic and `\n` on disk. Fields with a tab or a line
  break are refused (they would break the file).
- `history.jsonl`: `{"t","text","app"}` a line, rewritten (forget, clear) under an exclusive
  flock on `history.lock` that mars-dictate takes too, in `spawn_blocking`, mode 0600. A file
  that isn't UTF-8 is never rewritten. Listed: last 7 days, newest first, at most 400. Ids are
  `t` to the millisecond (`-2`, `-3` for the same t). `app` is the window class; its name and
  icon come from the desktop entries (id stem, last dot part, StartupWMClass), loaded at the
  first history publish and kept until core restarts.
- `day` and `sub` are not in the INTERFACE row; the ui's Dictation.qml reads them, so core
  computes them in the local time zone, as `window.py` did.
- Tests use the test profile with `XDG_DATA_HOME` in a temp dir and a fake `wl-copy` on PATH
  (`tests/dictate_window.rs`); nothing touches the user's files.

## words.tsv (store.rs, `panels/dictate/store.py`)

- `heard <TAB> meant` lines; `#` lines are comments, kept on a rewrite (or the header when there
  are none). A key met again keeps its first place and takes the later value, as a Python dict
  does. Rewritten sorted, through a temporary file beside it so mars-dictate never reads half
  of one.
- A file that isn't UTF-8 makes Python raise. Here it is never rewritten (a rewrite would
  replace it): the Undo fails and says so.

## Goldens

`goldens/make_dictate.py` writes `goldens/dictate.jsonl` from DictatePanel on a stand-in: a hide
runs on_hide at once (see "Shown" above), time.monotonic() is frozen and moved by the events.
The Rust test drives a Pill with the module's timers the same way, and the Undo through store.rs
on a temp words.tsv.
