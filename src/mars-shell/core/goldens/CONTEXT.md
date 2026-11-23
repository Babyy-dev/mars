# Goldens

Each `make_NAME.py` runs today's Python (`../mars-legacy`) and writes `NAME.jsonl` beside it:
`python3 -I goldens/make_NAME.py` from `core/`. A golden is regenerated only when the Python
changed, never to make a test pass.

## make_media_panel.py

`media_panel.jsonl`: art.py's `accent_of` on images made by formula (never a cover), carried as
hex with the palette PIL's quantize gave; wave.py's band levels from made-up cava lines;
`Players.hidden()` on a stand-in Players with made-up endpoints, streams and a process tree.

## make_emoji.py, make_emoji_place.py

- `emoji.jsonl`: over the repo's real `emoji.tsv` and `kaomoji.tsv` (the Rust test reads the
  same files from the repo), data.py's words(), score(), frecency() and load_state(); grid.py's
  sections and frequent() on a stand-in panel for every tab, with and without a search, the
  Kitchen's with a small made-up mash-up table carried in the case (some partners not in the
  data, as in the real list); and compose.py's emoji_matching(). The clock is frozen. A state
  is recorded once as an `a state` case; the cases after it name it by `n`. The state includes
  a glyph that isn't in the data on purpose. A `state` case Python fails on is marked `raised`.
- `emoji_place.jsonl`: `place` cases run place.py's placement() with made-up Hyprland answers
  through a stand-in hypr() (monitors at offsets, scales and turned; caret known, active
  without a place, none, or the plugin missing, which Hyprland answers with text that isn't
  JSON; a window or none; the pointer inside it, outside, or unknown; sometimes no answer at
  all). The picker sizes include the ui's and today's. `has` cases are kitchen.py's
  kitchen_has() for every emoji with no list and a made-up one; `sticker` cases its
  sticker_file() names and URLs.

## make_clipboard.py, make_clipboard_svg.py

- `clipboard.jsonl`: made-up `cliphist list` lines (never the user's history) through
  clipboard.py's classify(), Item, cache_path(), make_row's text and matches(). Copied files
  point into a temp tree at a fixed path (`mars-clip-golden` in the temp dir), because
  file_kind() asks the disk: the first line of the golden lists the tree, and the Rust test
  makes the same tree there. HOME is a fixed path so the `~` rows are stable.
- `clipboard_svg.jsonl`: clipboard.py's pixbuf() over made-up SVG files (pixels, other units, a
  viewBox alone, wide, tall, tiny, broken); each case is the SVG's text and the thumbnail's
  size, or null where GdkPixbuf can't read it.

## Shared helpers and data scripts

- `styled_text.py`: Python's Pango markup from look.markup turned into the StyledText core
  sends (inbox/CONTEXT.md): its three spans as `<code>`, `<font color="#73808080">` and `<b>`,
  a line break as `<br>`, every space but a lone ASCII one after a word as a character
  reference. The inbox goldens record both the Pango and this.
- `broadway.py`: a GTK display of the goldens' own for goldens that need real widgets (the
  inbox's chat list and thread): gtk4-broadwayd in a temp dir, never the session's compositor.
  Import it before Gtk; the daemon is stopped by its pid when the script ends.
- `make_symbols.py` writes `daemon/src/modules/launcher/symbols.tsv`: the launcher's symbol
  table from Python's unicodedata (extras.py `SYMBOL_RANGES`), one `CHAR<TAB>name` line each,
  the name lowercased with dashes as spaces, as `extras.symbol_table()` keeps it.
- `make_unicode.py` writes `daemon/src/modules/media/unicode.tsv`: the Unicode rules media's
  text logic relies on, from this Python's unicodedata so the version matches what today's code
  sees: `A start end` runs where `str.isalnum()` is true (hex), `F cp seq` `str.casefold()`
  where it isn't the character itself, `D cp seq` NFKD where it changes the character (Hangul
  syllables left out: they decompose by formula).
- `snap_sysroot.py DIR` records this machine's power sysfs files as a fake root for the power
  tests (INTERFACE 7.2, `MARS_SYSROOT`). Read-only: only the small text files
  `panels/power/system.py` and the bar's battery source read; the battery's serial is blanked.

## make_spawn.py, make_record.py, make_setup.py

- `spawn.jsonl`: `shared/spawn.py`'s `launch()` with `subprocess.Popen` and `shutil.which`
  replaced by recorders (nothing is started), for each of today's call sites, next to the
  command the ui sends core for the same thing: Sound Settings (sound/look.py `SETTINGS`), the
  calendar's Google link (`GOOGLE_SETTINGS`, read from calendar/panel.py's source because that
  file imports GTK at the top), the bar's CPU click (btop in `$TERMINAL`, set and unset), a
  link, a desktop entry and an action of one, a plain command; each with uwsm-app installed and
  without. core starts apps in its own scopes now, so tests compare only the uwsm-app cases: the
  command after `uwsm-app --` is what core runs, in a scope. Plus what `host.main()` takes out
  of the environment, read from host.py's source
  (running it would start GTK).
- `record.jsonl`: the bar's Recording source reading pid and start files written to a temp
  dir, GLib's timers replaced by a recorder and `time.time()` frozen; the bar's pill shows the
  result on a stand-in bar. Pid "self" is a live process (the generator, then the test), "dead"
  one that has exited. Cases where Python raises are marked `raises` (core says not
  recording). It ends with a run: not recording, the script says it started, ticks, the
  recorder dies.
- `setup.jsonl`: `SetupPanel` driven by random runs of front-door messages, keys (they reach
  the sheet only while it's up), waits (its 1 s clock timer fires while shown) and `fire` (the
  first one-shot timer due hides the sheet, and a hide drops the rest).

## make_launcher.py

- `launcher.jsonl`: a frozen world is set up in a temp dir before anything is imported (the
  modules read their paths at import, hence the `importlib` imports after it): made-up desktop
  entries in two data dirs, a frecency file, VS Code's storage (`STORAGE`: folder ->
  workspace.json or None, state.vscdb age in seconds) with fixed modification times,
  timers.json, Hyprland's clients and binds (hypr.query replaced), TZ=Europe/Berlin,
  LC_ALL=C, XDG_CURRENT_DESKTOP=Hyprland, HOME=/usr (projects under /usr show as "~/…"), and
  `time.time()` frozen at `NOW` (2026-11-18, a Wednesday).
- Gio leaves out an entry whose Exec program isn't installed, so the entries' programs are stubs
  in the world's own bin (the first golden line lists them; the Rust test makes the same).
- The `when` cases run at several "now"s in Berlin, including both sides of the 2026 spring gap
  and fall back, and new year's eve.
- Then the real functions run: calc.results/slow/qalc_query, when.read and its texts,
  timers.results, extras.results, lookup.prefixed, results.text_score/best, things.match over
  settings.Settings(...).things() (fake bar clients built from the `STATES` fixtures; `away` is
  Bluetooth off with devices paired, Wi-Fi joining, no player, no backlight), and
  `LauncherPanel.update` (the whole pipeline) with a stand-in `self` whose show_results records
  every row, `SHOWN` raised so ties compare in full. settings.py keeps its VPN place rows while
  profiles() hands back the same entries, so the fixture gives one profile per group.
- `act` cases: every side effect settings.py and timers.py reach is replaced by a recorder that
  writes down the core command doing the same thing; that translation table is the one in
  `daemon/src/modules/launcher/CONTEXT.md` ("What Enter does"). The Bluetooth recorder answers
  Powered as done, so what waits for it goes on, and fails Connect, to record what the Python
  says about a failure.

## make_launcher_act.py

`launcher_act.jsonl`: what Enter does on the rows that aren't Things, with spawn.py's launch()
and copy(), hypr.eval and timers.start replaced by recorders that write down the core command
doing the same (the table in launcher/CONTEXT.md, "The other rows' Enter"): extras' web,
`:sh`, colour and symbol rows, calc's copy, shortcuts' bindings (made-up binds through a
stand-in hypr.query), a new timer's row. Then timers.py's own work with its subprocess, os and
clock replaced: arm()'s systemd-run words up to `--` (its `--setenv=PYTHONPATH` is the
Python's ExecStart, which core changes, so the test leaves it out), ring()'s notification
(kind, title, body: on time, late, a timer or not) and add()'s entry. SHELL is fixed in the
first line; the test swaps it for the one it runs with. TZ=Europe/Berlin, the clock frozen.

## make_calendar.py

`python3 -I goldens/make_calendar.py` writes `calendar.jsonl` and `calendar/*.ics`;
`--real` writes the user's real calendars, anonymized, outside the repo
(`~/.cache/mars/core-goldens/`).

panels/calendar/events.py's gather() runs for real (icalendar, x_wr_timezone,
recurring_ical_events) on made-up calendars that use every feature the expansion has (repeats
of each kind, EXDATE, RDATE and periods, moved, cancelled and THISANDFUTURE instances,
SEQUENCE, time zones and their DST gaps and folds, floating times, X-WR-TIMEZONE, declined
invitations, meeting links, escapes, folded lines), for several "today"s and two local zones.
`--real` does the same over copies of `~/.cache/mars/calendars/*.ics` whose texts are replaced
by hashes and whose addresses and links by made-up ones (times, rules and zones kept): the
user's schedule never enters the repo. Also: configured() over config texts, Calendar.where,
cached()'s file name.

## make_claude.py

Feeds a corpus (hand-picked edge cases, then seeded random inputs) to the functions of
`mars_shell/panels/claude` that the Rust port mirrors, one line per case
`{"fn": NAME, "in": INPUT, "out": OUTPUT}`; `daemon/src/modules/claude/goldens.rs` must give
the same outputs. It imports only GTK-free files.

## make_bar.py, make_net.py, make_swipe.py

- `bar.jsonl` hand-picked cases: today's laptop, a second monitor taking the persistent
  workspaces, a special workspace, one without an id, an active one above 10, none at all.
- `net.jsonl`: Wi-Fi cases include a saved network out of range and a network on another
  device (not listed); a later case has the same networks with the levels moving (the list
  keeps its order) or one more heard. A case with no manager is iwd not running. Bluetooth:
  two found devices swap places by signal while the list keeps its order until the set
  changes (a third one comes).
- `swipe.jsonl` hand-picked cases: under 5 units moves nothing; a right-ish drag to the left is
  inverted; one past the cap; a vertical one is Hyprland's other gesture; four fingers aren't
  ours. Random moves are dithering, vertical, or a swipe that changes its mind.
