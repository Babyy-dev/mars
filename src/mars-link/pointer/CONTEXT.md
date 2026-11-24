# mars-link-pointer

The laptop's pointer and keyboard moving onto a paired Android device past a screen edge
(universal control). Pure logic plus the USB accessory HID requests; the daemon (`../daemon`)
holds the board on D-Bus and runs `Pilot` against the InputCapture portal + libei and the cable
HID (`../daemon/src/universal/CONTEXT.md`). Nothing here captures input or touches Bluetooth:
the Bluetooth HID route is `../bluetooth` (its `Port` is an `HidSink`).

## Shape

- `display.rs`: the four numbers the pointer needs: pixels across and down as the screen is
  turned now, rotation 0/90/180/270, density in dpi. Sizes come in two `Units`: `Android`
  (`px * 160 / density`, rounded, as `Configuration.screenWidthDp`) and `ExtendedOutput`
  (`px * 120 / scale_steps`, the size of the Hyprland output an extended device gets, whole by
  construction). A turned tablet swaps its sides. The whole-scale size lost as the general
  logical size: for some screens the nearest whole scale is far off (a 2176x1812@420 fold is
  829x690 dp but 1088x906 at scale 2), which would distort the arrangement.
- `screen.rs`: the whole `mars.display` body (the contract is in the daemon's CONTEXT.md):
  the display plus `xdpi`/`ydpi`, corner radii, cutouts and folds, all in pixels of the
  current rotation. Bad width, height, rotation or density refuse the packet; the shape is
  forgiving: an unbelievable dpi (outside 50-2000) is unknown, corners are capped at half the
  shorter side, cutouts and folds are clamped to the screen and dropped when empty, a hinge
  given as a zero-width line gets 1 px, an unknown fold orientation is read from its bounds,
  an unknown state is flat. Values are lower-cased, so `VERTICAL` and `HALF_OPENED` (Jetpack's
  names) read too. `size_mm` and the `*_in(PointScale)` views are what D-Bus shows.
- `board.rs`: where the shell placed each device (`Rect` in the compositor's logical layout,
  the whole set replaced on each placement) and the Hyprland output of each displaying one.
  Screens live in the daemon's registry, not here. A device used as a screen (`set_output`,
  `../display`) keeps its place but has no `pointer_place`: the pointer reaches it as a real
  output, so no barrier goes on its edges. `shown` pairs its place with its output (`Shown`).
  `places_but` lists the other devices' places in key order, so the same set compares equal.
- `chain.rs`: devices placed against other devices (phone | tablet | laptop). Two rects are
  `neighbour`s when they touch (equal coordinates) along at least `SHARED_EDGE_SHARE` (0.2) of
  the shorter of the two sides, 1 px of slack (the shell's arrangement uses the same rule).
  `Shown` maps a spot along a side of a displaying device's place onto the same side of its
  output in proportion (`along_to_output` / `along_to_place`, `edge_on_output`): the output is
  sized from the device's px and scale, the place from its physical size, so the two differ.
  `World::past(place, side, along)` says what lies past one side of a device at one spot:
  a laptop screen touching that side there (`Past::Laptop`, the landing spot 24 px inside it),
  else a displaying neighbour whose output is one of the screens (`Past::Laptop` on its output,
  mapped), else a ready neighbour device (`Past::Device`, the first by key), else `Past::Wall`.
  An output missing from the screens counts as nothing there. `World::way_home(place)`: the
  place touches a laptop screen, or neighbours a displaying device whose output is a screen, or
  neighbours a ready device that has a way home itself (each device walked once).
  `output_under` finds the displaying device whose output an entry edge lies on, for a device
  that does not touch that edge itself.
- `edges.rs`: a placed device touches one or more screens (InputCapture zones). Hyprland
  (0.57, `isBarrierValidAgainstMonitor`) only takes a barrier that covers one screen's WHOLE
  side: a right or bottom one at `x + width` / `y + height`, a left or top one at `x` / `y`,
  from the side's start to `start + length - 1`; anything shorter, or a line another screen
  also touches, is refused, and with `input-capture:enforce_barriers` that is a protocol error
  that kills xdph's connection (seen live 2026-11-21). So `barriers` makes one `Barrier` per
  (screen, side) with every device touching that side as a `Stretch` (the touching part, used
  for entry and the way back), and skips a side another screen touches (`Plan::blocked`). A
  device that touches only other devices gets no barrier. A device that is a `neighbour` of a
  displaying device's place gets a stretch on that device's output (a zone like any screen),
  on the same side, mapped in proportion (`Shown::edge_on_output`); one that touches the
  output itself keeps only its own stretch.
  `valid_for_hyprland(screens, line)` is Hyprland's own check, copied exactly (one screen
  whole-side match, no partial match on any other); the daemon runs it before asking.
  `Barrier::entry` picks the stretch holding the cursor (else the nearest) and clamps the
  cursor onto it. `Edge::landing` is the laptop spot for a hand-back: 24 layout px inside the
  screen, clamped along the edge.
- `report.rs`: HID descriptors and reports. Mouse: 5 buttons, 16-bit relative X/Y, wheel,
  horizontal pan (7 bytes). Keyboard: boot layout, modifiers + 6 keys (8 bytes). The USB
  accessory registers each as its own HID with no report id (the trial's shape); the Bluetooth
  report map is the same two with report ids 1 and 2, and each report characteristic carries
  the bytes without the id.
- `keys.rs`: evdev key codes (what libei sends) to HID usages, and the held-keys report.
- `crossing.rs`: the state machine (below). Time is passed in; it returns acts.
- `pilot.rs`: runs `Crossing` against an `HidSink` and a `CaptureControl`; a failed send is
  fed back as `SendFailed` at once. It feeds or disarms the `StallGuard` after every event.
- `stall.rs`: a thread that runs a callback when it is not fed within its limit.
- `accessory_hid.rs`: Android Open Accessory HID requests over any `VendorControl` (nusb's
  device in use, a fake in tests): register 54 (value = HID id, index = descriptor length),
  descriptor 56 in 64-byte chunks (index = offset), event 57, unregister 55. Async
  (`VendorControl`) and blocking (`BlockingControl`, nusb's `wait()`, for the driver thread)
  forms send the same requests.

## Crossing

- A device can be entered only when it is ready: display known, placed, and listening (the
  route confirmed: Bluetooth HID reports subscribed, or the accessory HID registered). The
  driver sets barriers only for `Crossing::ready()`; an entry that races a device going away
  is released at once with the pointer put back on the laptop's side of the edge.
- Entering homes the device's pointer: one report of the largest move up-left (Android clamps
  it into the corner), then the move to the spot beside the laptop pointer. From then on the
  laptop tracks the device pointer exactly. This needs Android's mouse acceleration off
  ("Enhance pointer precision" on Samsung): with it off, 1 HID unit moved 2.04 px on the
  Tab S10+ at any speed (`PX_PER_HID_UNIT`); with it on, tracking can't work.
- Motion: laptop logical px (already accelerated by the laptop) times the device's pixels per
  layout px, per axis, from its placed rect (`width_px / rect.width`), divided into HID units
  with the remainder carried. The shell sizes the rect from the device's physical size, so the
  pointer crosses the device at the speed it crosses the screens; without a rect the logical
  size is used. Right after a rotation, until the shell's new rect arrives, the old rect's
  proportions stretch the motion slightly; re-homing keeps the position right.
- Leaving: pushing 40 layout px past any side (per axis, summed while the push continues,
  reset by moving the other way and by meeting a wall; only an axis the event itself pushed
  past the side is looked at, so sliding along a wall never hops), not within 300 ms of homing
  (the first wobble after entering otherwise bounced straight back). The spot is the device pointer mapped to layout
  coordinates through the device's rect; `World::past` decides:
  - a laptop screen (`Event::Screens`, the portal's zones, sent before each arm) → hand back
    with the laptop pointer at the matching spot;
  - a displaying neighbour (`Event::Shown`) → hand back onto its output, the spot mapped from
    its place to its output;
  - a ready neighbour that sharing covers (`set_reachable`, the armed set) → hop: held keys and
    buttons let go on the first device, `Left(Why::Hopped)` then `Arrived` (the driver moves
    the keyboard), the next device homed at the matching spot along the shared side; the
    capture stays. The visit's start, last input and reader time carry over; a held Escape is
    let go like any other held key, so nothing of it reaches the next device;
  - nothing, or a device that isn't ready or shared → a wall: the pointer stays clamped.
  So phone → tablet → laptop walks back one step at a time. Without `Event::Screens` nothing
  counts as a laptop screen.
- Every other hand-back (below) works from any device in a chain and lands on the edge the
  chain was entered by, clamped along it (mapped onto the output whenever the chain was entered
  through one, whichever device holds the pointer now). An entry through a displaying device's
  output maps the cursor from the output side to the place side before homing.
- Turning the device while the pointer is on it: re-homed at the same fraction of the screen,
  and the 300 ms wait starts again. The shell then sends the new placement; leaving uses it.
- Hand-backs that need no input to arrive (a capture once held the user's pointer and
  keyboard for 3 minutes because events stopped being read):
  - the reader thread reports alive every tick; silent for 1 s → hand back;
  - no input at all for 30 s → hand back;
  - the device stops listening, its link drops, it is unplaced, or a send fails → hand back
    at once (a dropped link also marks the device not listening);
  - a change while visiting (a device's listening, link, place or shown output, the screens,
    the reachable set: `set_reachable` returns acts, `Pilot::set_reachable` runs them) that
    leaves the visited device no `way_home` → hand back at once (`Why::Stranded`);
  - the compositor ends the capture → state cleared;
  - `Pilot::set_visit_limit` (the trial's cap): a visit that long hands back (`Why::Limit`);
  - `Event::Stop` (sharing turned off, the daemon stopping, the capture failing): lets go and
    hands back (`Why::Stopped`);
  - `Event::FellBehind` (the driver saw input older than its limit): lets go, hands back;
  - `StallGuard`: when the loop itself stops (fed every tick while captured, limit chosen by
    the driver), the process exits, and the portal ends the session with the bus connection.
    A guard dropped while its thread panics fires at once, armed or not (a panic would
    otherwise drop it quietly and leave the capture with nobody to end it).
- Hyprland repeats a held key itself while capturing: a release + press pair of that key
  every 1/rate s after the repeat delay (`hypr-InputCapture.cpp`; here 600 ms, 40/s). A HID
  keyboard sends no repeats (the device repeats a held key), so a release of a key held at
  least `REPEAT_AFTER_HELD` (150 ms) waits `REPEAT_GAP` (60 ms): the same key pressed within
  it is a repeat and both are dropped, the key staying down on the device with its first down
  time; any other input first sends the waiting release; past the gap a tick sends it.
- Escape is held back: a tap reaches the device as press + release on its release; held for
  3 s (repeats included) it hands back, and nothing of it reaches the device. Held buttons and
  keys are let go on the device before any hand-back it can still hear (every one but a lost
  link, a stopped route or a failed send; the compositor ending the capture included).
- Scroll: continuous scroll at 15 px per wheel step, discrete at 120 per step, summed; the
  driver passes one or the other for a frame, never both.

## Not carried (later)

- Touchpad gestures don't cross: InputCapture/libei carries motion, buttons, scroll and keys
  only, and the device sees a mouse. Route: a HID multi-touch digitizer fed from the
  touchpad's raw evdev contacts while captured (needs a udev read rule); check Hyprland's
  gesture handling during a capture first.
- Reverse direction (device keyboard/touchpad driving the laptop): an accessibility service
  can filter hardware keys and, from API 34, observe mouse motion; the laptop injects through
  a virtual pointer/keyboard.
- Not done: dragging a held button across an edge, media keys (Consumer page HID).

## Tests

Unit tests per file; `tests/crossing.rs` drives `Pilot` with a fake sink and capture through
entering, leaving, Escape, each hand-back, held keys, a broken sink, rotation and scrolling,
and Hyprland's exact repeat pattern (Escape held, a letter held, a quick double tap).
`tests/chain.rs`: a hop out to a phone and back one device at a time, walls (nothing there, a
phone not listening or not shared), a safety net on the second device, a phone beside a
tablet used as a screen entered and left through the output, the phone stranded when the
tablet stops listening, loses its link, is unplaced or unshared or the output stops being a
screen, sliding along a wall after pushing into it, an output missing from the screens as no
way back, a safety net after an entry through an output and a hop, and a held Escape let go
on a hop.

`examples/accessory_square.rs WIDTHxHEIGHT DENSITY`: the only thing here that touches a real
device. It registers the accessory mouse on the one Android device on USB, plays an entry from
the laptop's right edge, a square and a push back through `Pilot`, prints where the laptop
pointer would come back, and unregisters. It captures nothing on the laptop. Run it only with
the device's owner watching.
