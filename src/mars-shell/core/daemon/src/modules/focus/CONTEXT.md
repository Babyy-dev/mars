# focus

Gives the app of the focused window a bigger CPU share and keeps 2 GiB of its memory out of
swap, so it and the shell keep their frames while other apps (a browser with many tabs, builds,
Gradle) are busy or fill RAM. No topics, no commands.

## The lever

- The app's systemd unit gets `CPUWeight=500` and `MemoryLow=2G` through the user manager's
  `SetUnitProperties` (runtime, so it lasts until reboot at most), and goes back to "not set"
  (`u64::MAX` for the weight, `0` for MemoryLow: `u64::MAX` there would mean infinity) when its
  boost ends. The slices above get the same, since a child's protection is capped by its
  parent's. `app.slice` carries 2G of static MemoryLow for this (mars/.config/systemd/user/
  app.slice.d), so two apps boosted at once (one lingering) share it. Never a raw write to cgroupfs: systemd rewrites those on a reload.
- Only scopes under `app.slice` are apps (what core's spawn and `mars-app` start). Services there (mars-ui,
  mars-core, portals) carry static weights of their own; `session.slice` (Hyprland) and
  `background.slice` are never touched. A window whose process is anywhere else gets nothing.
- 500 stays under the shell's 1000 (mars-ui.service, mars-core.service), so the shell still
  wins inside `app.slice`. Nothing is ever set below the default 100.
- The user manager delegates `cpu memory pids` only, so weights are the only CPU lever.

## Why the slices above the scope are raised too

A weight only competes with its siblings. An app scope sits in `app.slice/app-graphical.slice`;
Gradle sat in a scope right in `app.slice` (VS Code's), a sibling of `app-graphical.slice`.
Raising only the scope beats other graphical apps but not that. So every slice between
`app.slice` and the scope gets the boost too, while any boosted app is under it. `app.slice`
itself is not raised: that would take share from `session.slice`, where Hyprland is.

Raising `app-graphical.slice` also lifts the unfocused graphical apps against scopes right in
`app.slice`; inside it the focused app still has 500 against their 100.

## Programs an app started

Inside the focused app's scope, a process whose `/proc/PID/exe` differs from the window
process's is moved to a new scope `<app scope>-work-<first pid>.scope` in `app.slice` (weight
not set) with `StartTransientUnit`. Its future children are born there. So a terminal's shells,
cargo and rustc, java, rust-analyzer, the claude CLI keep a normal share, while the app's own
helper processes (a browser's content processes, an editor's renderers and extension host: the
same executable) keep the boost. An executable replaced by an upgrade (`exe` ends in
` (deleted)`) still counts as the app's.

- `AttachProcessesToUnit` onto one work scope per app was tried first: the user manager refuses
  it ("Process migration not available on non-delegated units"), hence a new scope per move.
  Empty scopes go away on their own.
- The scope is scanned on each focus change and every 5 s while focused.

## Timing

- An app keeps its boost for 10 s after it loses focus, so switching back and forth costs
  nothing. Focusing it again holds it without end.
- `$XDG_RUNTIME_DIR/mars/focus-off` existing puts every boost back and stops moving programs,
  until it goes away (an A/B trial switches it). Checked at each focus change, every 5 s, and
  at once when Activity tells `focus.switched`.

## Putting back

- Each change is logged at info with the unit's name.
- At start, and when core stops (main.rs, before exit, within 2 s), every slice or scope under
  `app.slice` whose `cpu.weight` reads 500 is put back to not set. That undoes the boosts of a
  core that crashed or was killed. So no other unit there may be given exactly 500.
- A dev core observes: the module does nothing there.

## Schedulers

Cgroup weights are a CFS/EEVDF feature. A sched_ext scheduler decides for itself: scx_bpfland
1.1.4 ignores cgroup weights entirely (measured 2026-11-22: two 8-thread hogs at weight 500 and
100 got 1:1, `app.slice` against `background.slice` at 30 also 1:1), while it does honour nice
(nice 0 against nice 10: 5:1). Under bpfland this module changes nothing.
