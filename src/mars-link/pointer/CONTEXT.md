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
  the whole set replaced on each placement) and which are displaying. Screens live in the
  daemon's registry, not here. A device
  used as a screen (`set_displaying`, `../display`) keeps its place but has no
  `pointer_place`: the pointer reaches it as a real output, so no barrier goes on its edges.
- `edges.rs`: a placed device touches one or more screens (InputCapture zones). Hyprland
  (0.57, `isBarrierValidAgainstMonitor`) only takes a barrier that covers one screen's WHOLE
  side: a right or bottom one at `x + width` / `y + height`, a left or top one at `x` / `y`,
  from the side's start to `start + length - 1`; anything shorter, or a line another screen
  also touches, is refused, and with `input-capture:enforce_barriers` that is a protocol error
  that kills xdph's connection (seen live 2026-11-21). So `barriers` makes one `Barrier` per
  (screen, side) with every device touching that side as a `Stretch` (the touching part, used
  for entry and the way back), and skips a side another screen touches (`Plan::blocked`).
  `valid_for_hyprland(screens, line)` is Hyprland's own check, copied exactly (one screen
  whole-side match, no partial match on any other); the daemon runs it before asking.
  `Barrier::entry` picks the stretch holding the cursor (else the nearest) and clamps the
  cursor onto it.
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
  proportions stretch the motion slightly; re-homing keeps the position right. Leaving: pushing 40 layout
  px past the edge that faces the laptop, not within 300 ms of homing (the first wobble after
  entering otherwise bounced straight back). The laptop pointer comes back at the matching
  spot along the barrier.
- Turning the device while the pointer is on it: re-homed at the same fraction of the screen,
  and the 300 ms wait starts again. The shell then sends the new placement; leaving uses it.
- Hand-backs that need no input to arrive (a capture once held the user's pointer and
  keyboard for 3 minutes because events stopped being read):
  - the reader thread reports alive every tick; silent for 1 s → hand back;
  - no input at all for 30 s → hand back;
  - the device stops listening, its link drops, it is unplaced, or a send fails → hand back
    at once;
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

`examples/accessory_square.rs WIDTHxHEIGHT DENSITY`: the only thing here that touches a real
device. It registers the accessory mouse on the one Android device on USB, plays an entry from
the laptop's right edge, a square and a push back through `Pilot`, prints where the laptop
pointer would come back, and unregisters. It captures nothing on the laptop. Run it only with
the device's owner watching.
