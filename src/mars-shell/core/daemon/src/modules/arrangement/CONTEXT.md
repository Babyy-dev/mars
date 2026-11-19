# arrangement (INTERFACE 3.1h)

Where the screens sit and how each one is used: the core half of Settings > Arrangement. It
replaced nwg-displays. The page (ui `qml/settings`) only shows the state and sends commands;
its drag uses its own copy of `snap` (geometry.rs), and both copies are tested against
`tests/fixtures/arrangement/snap.json`, generated from the design prototype.

## Files and who reads them

- `~/.config/mars/arrangement.toml` is the truth, written only by this module: `latest` (the
  set of screens last in force), `[choices]`, then one table per set of connected screens
  (`[layouts."ID + ID"."ID"]`, the set being the sorted ids), each screen's fields under its
  id. With `remember` off the file holds only the latest layout. Core is its only writer, so it
  is regenerated whole; a file that can't be read or doesn't parse is moved to
  `arrangement.toml.broken` and the screens start over from monitors.lua. A monitors.lua that
  exists but can't be read is never written again by that core.
- `[waiting."CONNECTOR"]` holds rules from the imported monitors.lua for connectors that had no
  screen at import (today's DP-1 mirror). A screen that later arrives on that connector, in a
  set never seen, takes that rule instead of the `new_screen` choice, once. Import also reads
  the file setup.sh writes on a new machine: `output = ""` is the rule for every screen
  without its own, and `preferred` / `auto` leave the mode and scale to core.
- Every layout that arrives (remembered, built, or from a waiting rule) is put right first:
  exactly one main screen, nothing overlapping, and a mode the screen offers (the stored rate
  at that resolution, else the fastest there, else the preferred mode; the scale is
  re-checked for whole pixels). A hand-edited file or a different screen on an old port can
  hold anything.
- `~/.config/hypr/monitors.lua` is rewritten after every saved change, in the shape
  nwg-displays wrote (one `hl.monitor({...})` per connector, one plain `key = value` per field),
  because Hyprland reads it at login and `mars-clamshell` parses it with a regex on every lid
  and hotplug event. It is a stow link into the repo (untracked there), so the write goes
  where the link points; replacing the link with a file would make the next `stow -R` fail.
  Its workspace rules keep their handles in the Lua global `mars_arrangement_workspaces`, so
  each apply turns the previous ones off first (`pcall`: a reload may have expired them).
- `[choices] lid` (`"keep"` or `"sleep"`) is for `mars-clamshell` (Python, `tomllib`): what a
  shut lid does with another screen connected. Core does nothing with it.
- `$XDG_RUNTIME_DIR/mars-shell/arrangement-trying` (a test or dev core: `<core
  dir>/mars-shell/`, as the claude module's flags) exists while a trial waits, for
  mars-clamshell: it re-applies monitors.lua after hotplug, which would undo the tried change.
  Made when a trial starts, removed when it ends however it ends, and at every start.
- `<core dir>/arrangement-smooth`: the Hyprland instance signature, then `on|off<TAB>ID` for
  each screen whose `vrr` Hyprland has not taken yet (see below). A new login starts it empty.

## Hyprland 0.57.2 facts this module relies on

- Rules go through `eval` as one batch of `hl.monitor` calls, in order: the main screen, the
  other lit ones, mirrors, then the ones turned off. A mirror needs its source lit, and a
  screen that mirrors the panel must be told it stands alone before the panel goes dark
  (mars-clamshell learnt both). Nothing ever leaves no screen lit: a layout always has a main.
- A rule from `eval` applies on the next frame Hyprland draws. Nothing applies while no screen
  is lit; a `reload` would, but it re-reads monitors.lua. So core refuses (`last_screen`) any
  batch in which no rule shows a picture, the lid counted: under a shut lid the external
  screens are all there is. Going back from a trial is refused the same way and waits.
- `eval` gets 8 s (a modeset can take seconds), not the 500 ms of a query. When it fails or
  times out, core reads `j/monitors all` again and publishes what Hyprland shows, through
  the wanted layout (`observed.rs`); if that differs from the saved layout, or the change was
  a tried one, it becomes a trial, so it goes back by itself. Going back that fails keeps the
  trial at `left: 0` and tries again every second.
- Core sends only what Hyprland doesn't already show. Per output it compares the mode (rate
  within 0.05 Hz), position (not for a mirror), scale (within 0.001: Hyprland reports
  1.60000002), transform, `mirrorOf` (a monitor id or a name), the bit depth from
  `currentFormat` (`2101010` is 10 bits) and `colorManagementPreset` (`srgb` without `cm`; the
  preset names for `edid` and `hdr` are unverified, and a mismatch only costs a send). `vrr`
  is not reported (and not applied alone anyway). A screen with an ICC profile is always sent:
  the profile is not reported. The workspace block goes with every batch, and alone when the
  owners changed; with nothing to send, nothing is sent, so a core restart sends nothing, and
  a core that died mid-trial mends what differs.
- `CMonitorRule::compare` ignores `vrr`, so a rule whose only change is `vrr` is not applied
  until the next login. `smooth.at_next_login` says so; a change that also touches another
  field of that screen's rule (or lights it) is applied whole and clears it. hdr.lua's notes
  have the measurements behind `vrr = 3` (on only for fullscreen video and games).
- `j/monitors all` lists turned-off screens too. Unverified: whether it keeps make, model and
  serial for a disabled output. One that comes without them takes the id of the screen saved
  on that connector, or it would come back as a new screen and be lit again. Only connectors with a DRM node
  (`/sys/class/drm/card*-NAME` under `MARS_SYSROOT`) count: headless test outputs and
  FALLBACK are not screens. `availableModes` lists the preferred mode first (the kernel's
  order).
- Monitor events (`monitoradded[v2]`, `monitorremoved[v2]`, `configreloaded`) are followed on
  a connection of this module's own, and read 1 s after the last of a burst. Core's own applies
  echo back as events; only a change of the connected screens (an id, or the port an id is on)
  is acted on, so they end there.
- Colour: no `cm` is today's vivid default, `cm = "edid"` the screen's own primaries,
  `cm = "hdr"` with `bitdepth = 10` HDR. `bitdepth` and `vrr` are always written, so hdr.lua's
  wrapper only fills them for rules written by hand.

## The lid boundary

`mars-clamshell` still owns the lid: it turns the panel off under a shut lid with another
screen connected, and back on when the lid opens. So while `/proc/acpi/button/lid/*/state`
says closed, core never sends a rule for the built-in panel, a screen mirroring it is sent as
a screen of its own (so `mirroring` is false: it comes from the rules in force), and the
panel's saved `use` is published as it is. monitors.lua never
turns the built-in panel off (a login without the other screens would have nothing lit); a
panel turned off on purpose is turned off by core when it applies the layout at start.

## Trials

A tried change lives only in memory; arrangement.toml and monitors.lua keep the saved layout.
Changes made while a trial waits join the tried layout and are kept or undone with it. The
settings module tells `arrangement.revert` whenever it finds no Settings window, and core
applies the saved layout of the connected set at every start, so no tried change outlives the
window or core.

## Identity and names

An id is `MAKE MODEL SERIAL` (empty words left out), so a screen keeps its place on another
port; two connected screens with the same id get ` on CONNECTOR` added, and a screen reporting
none of the three is its connector. Names: the built-in panel is "Built-in display"; else the
model, with the make's first word in front when the model doesn't start with it; a model that
is only a code (`0x4189`) gives "MAKE display". The diagonal in `detail` comes from the EDID
size, left out past 2.5 m (TVs report nonsense).

## Sizes

`best` is mars-clamshell's density rule: ppi / 150 for the built-in panel, ppi / 110 for
others, 1.5 for a 4K screen without a believable size (else 1), clamped to 1..3, then the
nearest of the scales in twentieths that give whole logical pixels. `sizes` are the five such
scales around `best`; a scale in use that is not among them takes the place of the one
farthest from `best`.

## A new screen

`new_screen = "ask"` extends at once and posts a note (`notify.post` with actions `Extend` and
`Mirror` and `answer_to: "arrangement.answered"`); Mirror switches it without a trial, and a
note left alone leaves it extended.
