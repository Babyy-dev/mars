# input

Settings > Keyboard & Mouse (core/INTERFACE.md 3.1i2). Facts the code can't show:

- The topic is what Hyprland has (`getoption`), not what settings.toml says: input.lua decides
  the defaults and the system's keyboard when `[input]` has no layout, and reading it back from
  Hyprland keeps that in one place. So a change is written, then the Lua file of each part it
  touches is run again (`mars_run_again` in hyprland.lua, through `socket::config_file_runs_again`), then the topic is asked
  again.
- Two parts: hypr/input.lua the keymap (kb_* only), hypr/input-feel.lua key repeat, the pointer
  and the touchpad. Only a layout, switch key or Caps Lock change runs input.lua: setting the
  keymap again resets the active layout group. A change touching both runs both, and a failure in
  one still runs the other (the first failure is the answer). Each file is run again whole, so it
  holds only `hl.config` calls and plain values; a window rule there would be added once more on
  each change (the per-app scroll speeds live in windows.lua for that reason).
- input-feel.lua's starting pointer and scroll speeds are its global `mars_input_defaults`,
  published as `sensitivity_default`/`scroll_speed_default` (Lua `repl`), so Settings measures a
  speed from the one place that sets it.
- Hyprland is asked for the topic only while someone follows it (the page is open): at follow,
  after an `input.set` and after a config load. Unfollowed, a config load costs nothing here.
- `kb_options` is written whole from Hyprland's current list: with no `kb_options` chosen,
  input.lua uses the system's options (minus `terminate:`), and those must survive a Caps Lock
  pick. A `grp:` option of the system's own (kbd-model-map gives two-layout rows one) is kept
  until another switch key is picked.
- The switch keys offered avoid the shell's bindings: Super+Space opens the launcher, so the
  first pick for a second layout is Alt+Space. xkb toggles on the key combination itself, so
  Alt+Shift also fires inside Alt+Shift+Tab, and Ctrl+Shift inside every Ctrl+Shift shortcut.
- xkb takes at most 4 groups, hence at most 4 layouts.
- The layout names and the catalog come from base.lst (xkeyboard-config, a dependency of
  libxkbcommon); nothing is kept. Publishing names only the layouts in use, in one pass with no
  sort, and `input.set` checks asked layouts the same way; only `input.layouts` builds and sorts
  the whole catalog.
- Hyprland has one pointer speed (`input:sensitivity`) for every pointer, touchpad included, and
  `gesture`'s own libinput context must use the same speed for its distances to be Hyprland's,
  hence `gesture.pointer_speed` after each change.
