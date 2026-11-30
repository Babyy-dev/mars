# hypr: Hyprland's workspaces, monitors and active window, and going to them

Reads are `j/` queries. The acting verbs (`--allow hypr`) are the only other requests sent, in
Hyprland 0.57's Lua form (the old `dispatch NAME ARGS` and `keyword` are gone):

- `hypr.focus_window {address}`: `dispatch hl.dsp.focus({ window = 'address:0x…' })` (a window's row, a running app's or open
  project's Enter).
- `hypr.focus_workspace {num}`: `dispatch hl.dsp.focus({ workspace = 'N' })`.
- `hypr.move_window {address, num}`: `dispatch hl.dsp.window.move({ window = 'address:0x…',
  workspace = 'N', follow = false })`, the overview's drop of a window on another card (you stay
  where you are). Never merged: two quick drops are two moves.
- `hypr.run_binding {keys}`: `eval mars_run_binding("KEYS")` (keys JSON-quoted), 150 ms after it was asked: the launcher's layer has gone and the
  window the user was in has the keys again. hypr/shortcuts.lua keeps each binding's action
  under its keys, because Hyprland lists bindings but can't run one.

Hyprland answers `ok`; anything else is the error, given back as `failed`. An address must be
`0x` and hex digits, because it goes into Lua source. A three-finger swipe needs nothing here:
Hyprland's own `hl.gesture({ fingers = 3, …, action = "workspace" })` (hypr/input.lua) switches
the workspace; the gesture module only follows the fingers for the bar's pill.

`hypr.overview {monitor?}` (reading, works observing) answers the workspace overview's model: the focused monitor (or the named one), its logical size
(transform swaps it), `reserved`, `active`, `rounding` (decoration:rounding), `wallpaper`
(mars-theme's file), and its workspaces above 0 plus the persistent 1-5 not on another monitor
plus the active one, then one `new` card numbered one past the last. Each carries its windows
(mapped, not hidden: a group's background tabs are hidden) at monitor-relative logical
positions, bottom to top: tiled under floating, older under newer (focusHistoryID), a
fullscreen one over the rest. `stable_id` is the window's ext-foreign-toplevel identifier.

## Bindings

`hypr.bindings` (reading, works observing) answers Settings' Shortcuts page:
`{"groups": [{"name", "bindings": [{"description", "combos": [["Super", "Shift", "W"], …], "demo"}]}]}`.
- `j/binds` has no room for a group and `eval` answers only `ok`, so core asks
  `mars_write_binding_groups(PATH)` (hypr/shortcuts.lua) to write `KEYS<tab>GROUP<tab>DEMO` lines
  to a file in the runtime dir, reads it and deletes it. KEYS is the name both sides give a combo
  ("SUPER+SHIFT+code:10": modifiers SUPER CTRL ALT SHIFT, then the key lowercase). A bind no
  bindings file grouped is "Other". DEMO is the bind's `demo` option (the scene the page plays,
  "" for none); a folded row takes its first bind's.
- Gestures are not in `j/binds` at all: the Lua wrapper of `hl.gesture`, and
  `mars_gesture_note` for the four-finger swipes core follows itself, write
  `MODS+gesture:FINGERS:DIRECTION<tab>GROUP<tab>DEMO<tab>DESCRIPTION`. They become rows after the
  key binds, shown as the modifiers, "3 fingers" and the motion (↑, ← →, Pinch).
- Kept: binds with a description, mouse ones too (Super + Left drag), not release, submap or
  `switch:` ones. Groups and rows keep the config's order; one description gathers all its combos.
- A family folds into one row: descriptions that differ only in a last word that is a number or a
  direction, on single-character keys with the same modifiers, in one group ("Go to workspace" on
  Super 0…9, "Move focus" on Super ← ↓ ↑ →). Up to 4 keys are spelled out, more show first…last.
  Volume up and down stay apart: their keys are named keys, not one row of the keyboard.
- Key names (`KeyCombo`, shared with the launcher): modmask bits 64 SUPER, 4 CTRL, 8 ALT,
  1 SHIFT; X keycodes 10-19 are the digit row by position (10 is 1, 19 is 0), 20 `-`, 21 `=`;
  XF86 keys not in the name table split into words at capitals and digits. A labelled key that
  sends modifiers with it is shown as its label without them: the Copilot key reaches Hyprland as
  F24 (keyd's chord, root/etc/keyd) or, with Super already held, as Super+Shift+F23; Fn+F5 as
  Ctrl+Super+XF86TouchpadToggle (the firmware holds Ctrl+Super).

## Sockets

- `$XDG_RUNTIME_DIR/hypr/$HYPRLAND_INSTANCE_SIGNATURE`, or none outside Hyprland.
- Queries (`j/workspaces`, `j/monitors`, `j/activewindow`) go on `.socket.sock`, one connection
  per request, as hyprctl does. Events are the lines of `.socket2.sock`. Several readers are
  allowed, so a dev core reads beside the live shell.
- `drag` (drag.rs) comes from the `mars-drag` plugin (`src/hypr/plugins/mars-drag`): `marsdrag>>start,<mimes>`,
  `marsdrag>>move,<x>,<y>` (layout logical px, ~60 Hz, only during a drag; the shelf measures
  proximity from it instead of an input zone that swallowed drops) and
  `marsdrag>>end,dropped|cancelled` on `.socket2.sock`. The plugin sends only the offered
  mime types, never the data, so "files" means a `text/uri-list` without `text/x-moz-url` (file
  managers), "url" means `text/x-moz-url` (browsers' links and pictures); `link.send` still
  checks each URL's scheme. The end keeps what the start offered (`image` is read by `link.send`
  when the drop arrives, which may be after the end), and a start and end in the same batch of
  lines are both applied.
- `hypr.pinch` (pinch.rs) comes from the `mars-pinch` plugin (`src/hypr/plugins/mars-pinch`):
  `marspinch>>begin,<serial>,<monitor>` (a pinch in), `marspinch>>spread,<serial>,<monitor>`
  (a spread with the overview open) and `marspinch>>end,<serial>`. Only the start and the lift
  come as lines; the gesture itself is in the plugin's shared memory, which the ui reads per
  frame. A begin and end in one batch still publish the new serial with `down: false`, so the
  ui acts on a new serial whatever `down` says. An end of another serial is not heard.
- A blocking query exists for threads of their own: the touchpad reader asks Hyprland's options
  and workspaces as a swipe begins. Other modules use the
  async one (the launcher's windows and bindings).

## Events

- The lines that arrived together cause one query each. When the event socket closes (Hyprland restarting) it tries
  again every 2 s.
- The bar reads the workspaces again after workspace and window events, plus
  `configreloaded` (a scale or monitor rule may have changed). The active window is read again
  after its own list of events (focus, fullscreen, title, window open and close, workspace and
  monitor focus).

- `openwindow` and `hyprskeleton>>reserved`, `claimed`, `released` and `cancelled` lines are
  told to the `launch` module as commands, in the order they came, before the queries that follow
  them (`reserved` as `launch.card_shown`). `cancelled` changes no slot: the `released` before it
  does.
- A reserved slot (the plugin's `hyprskeleton>>reserved,TOKEN,X,Y,W,H,tiled|floating`) is a
  window to Hyprland's counts but not to ours: `slots.rs` remembers the focused monitor's active
  workspace when a `tiled` line comes (the event carries none) and forgets it at `claimed` or
  `released`; those lines force a workspaces re-read, and `hypr.workspaces` and so the bar are
  published with the slots taken off `windows`. A `floating` card is no layout slot and is not
  counted; a line without the word is `tiled`. `moved` is not
  heard: a workspace id does not change with its monitor. A window that beats a card's show
  delay comes as `claimed` + `released` with no `reserved` before them: nothing was remembered,
  so nothing is taken off.

## Topics

- `hypr.workspaces {id: s(num), num, name, monitor, windows}` in id order. A workspace without
  an id (a special one can come so) is skipped, as the bar does.
- `hypr.monitors {id: connector, focused, x, y, width, height, transform, scale, logical_width,
  logical_height, active_ws}` in Hyprland's order. `width`/`height` are the pixel mode;
  `logical_*` the layout size. `monitor.rs` is the one place a monitor's logical size is worked
  out (pixels / scale, rounded as Hyprland rounds, swapped when the transform is odd: 1, 3 and
  the flipped 5, 7 turn it sideways; scale floored at 0.25, so a 0 never divides). The overview,
  emoji picker, lens, swipe gesture and arrangement all read monitors through it.
- `hypr.active {window: address?, class, title, fullscreen, pid?, opaque}`; Hyprland answers `{}`
  for none. `opaque` is the window's `opaque` prop (`getprop`, false with no window). Setting a
  prop sends no event, so SUPER+Backspace sends `custom>>mars-opaque` (`hl.dsp.event`) after its
  toggle and that line reads the active window again. Shell app windows draw their own glass and
  follow it (ui `AppWindow`, docs/adr/0005).
- `hypr.bar/CONNECTOR`, computed from the same two queries while some bar follows it: the slots
  the bar on that monitor shows: its own workspaces above 0,
  the persistent 1-5 unless another monitor has them, and its active one, in number order.
  `empty` (no windows) is drawn quiet, `active` carries the pill. Labels: workspace 1 is home,
  2-10 count from 1, any other is a dot. The topic is None when Hyprland has no such monitor
  (the bar isn't there; the topic is left as it was). Goldens: `core/goldens/bar.jsonl`.
- Until the first queries answer, the topics stay not ready.
