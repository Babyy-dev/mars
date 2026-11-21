# gesture: three- and four-finger swipes

A port of today's `panels/bar/swipe.py`, for the bar's workspace pill: it moves with the
fingers while Hyprland slides the workspaces (Hyprland only says which workspace won once the
fingers lift). Goldens: `core/goldens/make_swipe.py` (`goldens/swipe.jsonl`, 1,008 swipes,
10,024 moves, bit-equal). It never switches the workspace: Hyprland's own gesture
(`hl.gesture({ fingers = 3, direction = "horizontal", action = "workspace" })` in
hypr/input.lua) does, and no mars process ever did.

## Reading the touchpad

- Its own libinput context (the path backend) on a thread of its own: the same library Hyprland
  reads the touchpad with (aquamarine passes libinput's accelerated deltas), given Hyprland's
  pointer speed (`input:sensitivity` as the accel speed), so the distances are Hyprland's.
- The device is read, not grabbed: Hyprland still gets everything. That needs the `input` group
  (mars-overview's four-finger swipes need it too); without it nothing follows, and the pill
  moves only when the swipe ends.
- libinput is loaded with `dlopen` (`libinput.so.10`), as the Python's ctypes did: no build
  dependency, and a core without the library logs and goes on. The loader and the context are
  shared with `clicks` (`crate::util::libinput`); the gesture functions and the event numbers
  (800-802, `enum libinput_event_type`) come from libinput.h.
- No touchpad, or no access: look again every 30 s. The touchpad is the first of
  `/sys/class/input/event*/device/name` (sorted, under `MARS_SYSROOT`) whose name says
  "touchpad".
- At rest the thread sleeps in `poll()` with no timeout. A stopped module's thread notices at the
  next touchpad event that nobody listens, and ends.
- Reads only: no grab, no writes to Hyprland.

## Replaying Hyprland's rules (`track.rs`)

Following the fingers isn't enough: Hyprland's swipe waits for 5 units of travel to pick the
axis, caps the distance at one workspace, locks the direction and stops at an end. `Track`
replays them update by update as Hyprland 0.57's `CUnifiedWorkspaceSwipeGesture` does, reading
the `gestures:workspace_swipe_*` options when a swipe begins; a raw sum of the deltas drifted
from the screen.

## Decided

- New on purpose: a swipe doesn't start while `$XDG_RUNTIME_DIR/mars-touchpad-off` exists (the
  Python bar's pill moved while Hyprland ignored the touchpad).
- No `cancel` phase (the Python has none).

## The stream

`gesture.swipe {phase: "begin"|"update"|"end", from, to, progress}`: `begin` is a swipe's first
move, `update` the following ones (`to` the workspace it goes toward, `progress` 0..1 of the
way), `end` when the fingers lift (`to`: where Hyprland goes, or null: it stays). A swipe that
goes nowhere ends with `to: null`.

## Not done

The Python bar re-reads the workspaces 200 ms after a swipe ends; the `hypr` module follows
Hyprland's events anyway.

## Replaying details

- Hyprland's options and workspaces are asked through `hypr`'s blocking `j/` query when a swipe
  begins, as the Python's reader thread does.
- Hyprland's `CTrackpadGestures` picks the gesture after 5 units of travel;
  `CWorkspaceSwipeGesture` and `CUnifiedWorkspaceSwipeGesture::update()` move the delta and
  `endSegment()` decides where it ends. Numbers are f64 throughout, because the Python's mix of
  int and float gives the same values.
- The delta is clamped as `max(-distance, min(distance, new))`, in that order, as Python's
  min/max pick.
- At an end of the workspace row the delta goes to 0 (nothing that way). Past the last
  workspace, with no new ones allowed, it is also 0; with them, the target is a new
  workspace, `r+1`.
- Only a horizontal axis is ours: Hyprland picks the axis, and a vertical swipe is another
  gesture.

## Three and four fingers up and down (`vertical.rs`, `gesture.rise`)

mars-overview's touch.py, on the same libinput reader: libinput's four-finger swipe stands for
its centroid, read unaccelerated (touch.py read the mm from evdev itself). libinput normalises a
touchpad's motion to a 1000 dpi device and then, in its touchpad "constant" filter (the one
behind every `*_unaccelerated` delta), scales it by `0.9 * TP_MAGIC_SLOWDOWN` (0.2968), whatever
the pointer speed: a unit is 0.0254 / 0.26712 = 0.0951 mm (libinput 1.32 carries 0.26712 as one
folded constant). Taking a unit as 0.0254 mm read every distance and speed 3.7 times short: four
fingers down missed the 10 mm screenshot and a slow swipe up barely opened the overview. The
axis is picked once
the fingers moved 3 mm; sideways is someone else's gesture (Hyprland's). Three fingers are
followed the same way (the overview takes its screenshot on three down). Then
`{phase: "begin"|"update", fingers, travel}` (mm moved up since the fingers landed, down negative) and,
when a finger lifts or a fifth lands, `{phase: "end", fingers, travel, speed}`: mm/s over the last 80 ms
of moves. Not while `mars-touchpad-off` exists. Every message of a rise carries `super`: whether SUPER was held
on any keyboard when it began (EVIOCGKEY on each `/dev/input/event*`, read only; the same
`input` group). SUPER + four down is the lock's (ui `qml/lock`). What a rise does (open, close, screenshot) is
the overview's, which knows how far its zoom got.
