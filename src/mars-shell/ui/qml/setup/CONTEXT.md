# qml/setup

`src/mars-legacy/mars_shell/panels/setup.py` is the spec. Core's side: `core/daemon/src/modules/setup.rs`.

- setup.sh talks to core's front door, never to the ui. The sheet is up exactly while the `setup`
  topic's `sheet` is true, so `Main.qml` opens and closes it on that flag's changes (a ui that
  starts mid-run comes up with it). `open setup` also reaches the slot as a plain `ui.open`.
- A close that is not core's own (Esc, a click outside, Enter or Space once the run has ended) is
  reported with `setup.dismiss`; core then hides it, and while the run is going it sends the
  ending as a notification instead.
- The dots hop while the run goes and settle into a check (done) or a "!" (problems) as core's
  state turns; a sheet opened after the end shows the loader from the start and finishes it.
- `syncLoader` reads `progress.data` itself, not the `run`/`ended` bindings: a Topic's `onChanged`
  handler can run before bindings on its data update, which left the loader one message behind
  (a check while checking, dots at "All set").
