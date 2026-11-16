# qml/launcher

`src/mars-legacy/mars_shell/panels/launcher/` is the spec.

- Core reads what is typed (`launcher.query` -> `launcher.results`): apps, windows, projects,
  settings and devices in plain words, timers, key bindings, sums, colours, symbols, the web.
  Each row says what Enter does. Core keeps the generation's rows and their order; the ui keeps
  the selection.
- An answer for an older `gen` is dropped, except the empty query's rows asked when the launcher
  closed (`blankGen`): they show at the next open until core answers the new one.
- The selection returns to the first row on each answer, or stays on the row's id while a slow
  answer joins (`keep`).
- Keys: Enter or a click runs the row, then the panel closes unless core says `close: false`;
  Shift+Enter runs its other thing (shown at its right, "⇧↵ new window"); Alt+1..9 the row with
  that number (holding Alt shows the numbers); Down, Tab, Ctrl+J, Ctrl+N and Up, Shift+Tab,
  Ctrl+K, Ctrl+P move by a row without wrapping.
- Rows arriving within 150 ms of the open settle instead of growing into place.
- `lowLatency` is the frame pacer's mode for a panel typed into (`src/shell/CONTEXT.md`,
  "Frame pacing").
- The card's top is a fifth of the screen's height down, centred.
- Confirm rows (Restart, Shut down, Log out, Hibernate, a timer's cancel) are armed by core
  (INTERFACE 3.19 "As built"). The ui sends `launcher.activate` with the results' `rev` on every
  Enter or click and doesn't arm anything: a row whose id is in the results' `armed` draws its
  `confirm` text, and the reply's `title` (the same text) is drawn until the rows change. The
  panel closes only when the reply's `close` isn't false; an arming reply keeps it open and moves
  the selection to the armed row. A dev core in observe mode answers `denied` before arming, so
  the confirm text is only seen with `--allow launcher` (the second Enter would act).
