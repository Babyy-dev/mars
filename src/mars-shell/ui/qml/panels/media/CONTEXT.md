# panels/media: Now Playing

`src/mars-legacy/mars_shell/panels/media/` (panel.py, lyricsview.py, seek.py, widgets.py, wave.py,
art.py) is the spec; the lock screen's Now Bar (lock*.py) is `qml/lock` and `design/NowBar*`, not this panel.
Core's side: `core/INTERFACE.md` 3.13 and `core/daemon/src/modules/media/CONTEXT.md`.

`Media` is the popover (opening, keys, Detach); `MediaCard` is the card and what it shows, so
the Settings preview shows the same card. `following` gates the topics only an open panel needs.

## What comes from where

- `media.now` drives everything; the bar follows it too, so the panel's first frame already has
  the track. `media.players`, `media.lyrics` and `media.wave` are followed only while open: core
  looks lyrics up only while `media` is in `ui.shown`.
- The position is counted on in the ui (`PlayClock`) from `position` + `position_ts` (wall-clock
  ms) at `rate`, as INTERFACE 3.13 says. Core resends it only on a real change, so the playhead
  runs on one linear `NumberAnimation` from there to the end: a clock, not a motion, so it has no
  easing, and no JS runs per frame. Times, the seek fill, the current lyric line and the sung
  words all read that one `position`.
- A seek (arrows, a lyric line) shows at once, is sent after `mediaSeekSettleMs` of quiet (a burst
  of arrow presses sends one seek), and the player's own position is ignored for
  `mediaSeekHoldMs` after, as panel.py did: players report the old spot for a moment. A drag
  moves only the dot, the times and the lyrics, and seeks once on release. A refused seek (the dev
  core's observe mode) springs back to core's position when the hold ends.
- Lyric times are already in the player's clock (core applies the shift and the non-music cuts),
  so the ui compares them with the position plus `lead` and nothing else. A line changes when the
  position crosses the next line's time or falls before the current one's; only then is the line
  looked up again (binary search).
- The commands are core's acting verbs (`media/acting.rs`), refused by a dev core. Transport
  buttons send `media.control {cmd, debounce: false}` (the panel's skips are deliberate; only
  the bar's wheel is debounced), seeks `media.seek {pos}`, tabs `media.pick {player}`.
  `media.lyrics_retry` isn't built and nothing here sends it yet (the Python had no button).
- `[` / `]` send `media.shift {by: -1 | 1}`: steps, not seconds; the step (0.5 s in the Python) is
  core's. A right click on a line sends `media.mark_line {index}`. Core answers with new line
  times and a `caption` / `caption_seq`; a new `caption_seq` shows the caption in the corner for
  `lyricsNoteMs`.
- Whether the lyrics are open is the pref `media.lyrics_open` (`ui.pref.set`), the Python's
  `media.json`. They show only while the song has lyrics.
- `media.now.hidden` is a source a browser plays beyond what its player describes (streams.py):
  shown with the transport greyed, no seek line and no lyrics, the backdrop still flowing.

## Today's look, kept

- The card is 360 wide (other panels 340), hangs centred under the bar's media title and grows
  out of it; it can be dragged off the bar (`Detach`), and then its bottom edge stays put so the
  lyrics open upward.
- "Nothing playing" and a track crossfade (`Fade`) while the card takes the other page's height
  on `FIT` (the card's own fit, design/CONTEXT.md "Cards fit their content"; panel.py's Gtk.Stack
  interpolated the size on SLIDE_MS). Lyrics opening keeps its own slide, and the card follows it.
- The cover settles to `mediaArtPaused` while paused, its shadow lowers with it.
- The play glyph pops when it changes; the skip glyphs dart the way they point.
- Lyrics: the current line ~40% down the view, gliding there; the user's own scroll holds the glide
  off for `lyricsFreeMs`. Lines fade from 0.28 (to come) and 0.42 (sung) to full on `GLIDE`.
  The lyrics' Flickable clips: the fade layer only hides the lines scrolled out of the view, and
  unclipped they still took presses over the title and the space beside it, so a press there
  jumped to a line and the card couldn't be dragged off the bar (Qt bounds hit tests by `clip`).
- Word by word (NetEase timings only; LRCLIB lines light as a whole): each word fills with light
  from its left across a 22 px soft edge as it is sung, rises 1.5 px and stays up until the line
  ends, and a word held a second or more glows and swells while it lasts. The timings are core's,
  never guessed here.

## Missing from core

- Lyric auto-sync (autosync.py) is not built, so a song's lyrics move only by `[` / `]` or a
  marked line.

## Not ported, on purpose

- The cover's decoding, blur and brightness cap are a shader on a 64 px copy (`CoverWash`), not
  PIL, at PIL's sigma (22 px of 160). The Python's second, live blur over the
  moving copies is kept (`CoverBackdrop`): left out, the backdrop showed blotches with edges.
  The colours land close but not equal.
- The wave eases its bands on `Feels.voice` (attack 0.025 s, release 0.22 s); the Python's own
  rates (rise 18/s, fall 6/s) would be a `WAVE` envelope in feels.json, which also needs a line in
  `shared/spring.py`, outside mars-shell.
