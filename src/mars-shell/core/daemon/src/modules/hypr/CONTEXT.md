# hypr: Hyprland's workspaces, monitors and active window, and going to them

Reads are `j/` queries. The acting verbs (`--allow hypr`) are the only other requests sent, in
Hyprland 0.57's Lua form (the old `dispatch NAME ARGS` and `keyword` are gone):

- `hypr.focus_window {address}`: `dispatch hl.dsp.focus({ window = 'address:0x…' })`, as
  launcher/apps.py's focus() (a window's row, a running app's or open project's Enter).
- `hypr.focus_workspace {num}`: `dispatch hl.dsp.focus({ workspace = 'N' })`, the bar's
  pick_workspace().
- `hypr.move_window {address, num}`: `dispatch hl.dsp.window.move({ window = 'address:0x…',
  workspace = 'N', follow = false })`, the overview's drop of a window on another card (you stay
  where you are). Never merged: two quick drops are two moves.
- `hypr.run_binding {keys}`: `eval mars_run_binding("KEYS")` (keys JSON-quoted, as
  shortcuts.py's json.dumps), 150 ms after it was asked: the launcher's layer has gone and the
  window the user was in has the keys again. hypr/shortcuts.lua keeps each binding's action
  under its keys, because Hyprland lists bindings but can't run one.

Hyprland answers `ok`; anything else is the error, given back as `failed`. An address must be
`0x` and hex digits, because it goes into Lua source. A three-finger swipe needs nothing here:
Hyprland's own `hl.gesture({ fingers = 3, …, action = "workspace" })` (hypr/input.lua) switches
the workspace; the gesture module only follows the fingers for the bar's pill.

`hypr.overview {monitor?}` (reading, works observing) answers the workspace overview's model as
mars-overview's hypr.load() made it: the focused monitor (or the named one), its logical size
(transform swaps it), `reserved`, `active`, `rounding` (decoration:rounding), `wallpaper`
(mars-theme's file), and its workspaces above 0 plus the persistent 1-5 not on another monitor
plus the active one, then one `new` card numbered one past the last. Each carries its windows
(mapped, not hidden: a group's background tabs are hidden) at monitor-relative logical
positions, bottom to top: tiled under floating, older under newer (focusHistoryID), a
fullscreen one over the rest. `stable_id` is the window's ext-foreign-toplevel identifier.

Not yet here: `hypr.clients` (the launcher reads `j/clients` itself at each open).

## Sockets

- `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE`, or none outside Hyprland.
- Queries (`j/workspaces`, `j/monitors`, `j/activewindow`) go on `.socket.sock`, one connection
  per request, as hyprctl does. Events are the lines of `.socket2.sock`. Several readers are
  allowed, so a dev core reads beside the live shell.
- A blocking query exists for threads of their own: the touchpad reader asks Hyprland's options
  and workspaces as a swipe begins, as the Python's reader thread does. Other modules use the
  async one (the launcher's windows and bindings).

## Events

- The lines that arrived together cause one query each (the Python bar's `coalesced()` idle
  callback, in the same spirit). When the event socket closes (Hyprland restarting) it tries
  again every 2 s.
- The bar reads the workspaces again after the events in `bar/panel.py`'s HYPR_EVENTS, plus
  `configreloaded` (a scale or monitor rule may have changed). The active window is read again
  after its own list of events (focus, fullscreen, title, window open and close, workspace and
  monitor focus).

## Topics

- `hypr.workspaces {id: s(num), num, name, monitor, windows}` in id order. A workspace without
  an id (a special one can come so) is skipped, as the bar does.
- `hypr.monitors {id: connector, focused, x, y, width, height, scale, active_ws}` in Hyprland's
  order. Sizes are Hyprland's pixel mode: divide by `scale` for logical ones.
- `hypr.active {window: address?, class, title, fullscreen}`; Hyprland answers `{}` for none.
- `hypr.bar/CONNECTOR`, computed from the same two queries while some bar follows it: the slots
  the bar on that monitor shows (`bar/panel.py` `read_workspaces`): its own workspaces above 0,
  the persistent 1-5 unless another monitor has them, and its active one, in number order.
  `empty` (no windows) is drawn quiet, `active` carries the pill. Labels: workspace 1 is home,
  2-10 count from 1, any other is a dot. The topic is None when Hyprland has no such monitor
  (the bar isn't there; Python leaves it as it was). Goldens: `core/goldens/make_bar.py`.
- Until the first queries answer, the topics stay not ready.
