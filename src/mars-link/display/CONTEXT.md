# mars-link-display

A linked phone or tablet as one more screen of the laptop (the extended display). The laptop
makes a Hyprland headless output the size of the device's screen, captures it, encodes it as
H.264 and sends each frame over the link; the device shows it full screen and sends touches,
pen and mouse back, which the laptop injects as a pointer on that output. The daemon
(`../daemon`, `displays.rs`) holds one `Session` per device behind D-Bus.

Only `record` and `packets` build without the `laptop` feature (off by default; the daemon
turns it on, the tests and the example need it): the Android
crate (`../android`) uses them to route frames, and must not pull GStreamer or Wayland.

## Contract

### D-Bus (`org.mars.Link1`)

- `SetDisplay(s device, b on)`: turn a device's display on or off. Answers once the screen
  exists (or failed); the rest follows in `Displays`. Refused with words when the device
  isn't linked, hasn't told its screen, its app can't be a display, no workspace 91-99 is
  free, Hyprland refused, or the daemon runs with `--state` (tests: displays are off there,
  so a test never makes an output on the session it runs in).
- `Displays() -> a(sbss)`: one row per linked device that told its screen: key, able (its
  `mars.capabilities` listed `mars.display.start` as incoming), state (`off`, `starting`:
  the screen exists and waits for the device to show it, `on`: streaming, `paused`: the link
  dropped, the screen is kept for a grace), detail (why the last one ended or failed, ""
  otherwise; "" too when the person turned it off here).
- `DisplaysChanged()` on every change of a row.

### Packets (JSON, laptop and app; names in `packets.rs`)

- laptop → device `mars.display.start {}`: the laptop made a screen for this device and wants
  it shown. Sent again after the link comes back during the grace.
- laptop → device `mars.display.stop {}`: the screen is gone; close the viewer. Also the
  answer to a `ready` from a device that has no display on (a viewer left over).
- device → laptop `mars.display.ready {}`: the viewer is up and its decoder empty: send a full
  picture. Also sent after a decoder error or a frame it could not use.
- device → laptop `mars.display.ack {stream, frame}`: every frame up to this one has been
  shown or passed over (cumulative).
- device → laptop `mars.display.ended {}`: the person left the viewer (back, home, the
  notification dismissed); the laptop turns the display off ("Closed on the device").
- device → laptop `mars.display.input`, one of:
  - `{"touch": [{"id", "x", "y"}...], "tool": "finger" | "stylus"}`: every contact touching
    after the event (an empty list: all lifted); `x`, `y` are fractions (0..1) of the picture
    as shown. `"cancel": true` with an empty list when the system took the gesture.
  - `{"pointer": {"x", "y"}, "buttons": n}`: a mouse or a hovering pen on the device; `buttons`
    is Android's mask (1 primary, 2 secondary, 4 middle).
  - `{"wheel": {"dx", "dy"}}`: wheel detents, Android's sign (positive dy scrolls up).
  - Any of these may also carry `"pen": {"near", "touching", "x", "y", "pressure", "tilt",
    "orientation", "eraser", "buttons"}` when a pen made it: `near: false` (alone) when the pen
    left; `pressure` 0..1, `tilt` radians from upright, `orientation` Android's (0 the pen points
    up, positive clockwise), `buttons` Android's mask (0x20 side button, 0x40 the second). The
    old fields stay, so a laptop that doesn't know `pen` still gets a pointer. The app sends the
    pen's going away 100 ms after a hover exit or a lift (Android sends a hover exit before every
    pen touch; a pen that doesn't hover never sends one); side-button presses alone send nothing.

### Frames (binary, laptop → device, `record.rs`)

One link message per encoded frame. A link message's first byte says what it is (0 a file
chunk, 1 the core's own, `{` a JSON packet); 2 is a display frame:

| bytes | field |
|---|---|
| 0 | 2 |
| 1 | flags: bit 0 keyframe |
| 2..6 | stream (u32 BE): changes when the encoder restarts (a new size, the link back) |
| 6..10 | frame (u32 BE): 1, 2, ... within a stream |
| 10..12, 12..14 | width, height (u16 BE): the picture in px |
| 14..22 | captured at (u64 BE, µs, laptop's monotonic clock) |
| 22.. | one H.264 access unit, Annex B; SPS and PPS in front of every keyframe, no AUD |

The app's JNI hands these to Kotlin through `LinkCore.nextFrame()` (the whole message, byte 0
included); they never reach the notice stream.

## The screen (`session.rs`, `hyprland.rs`, `mode.rs`, `placement.rs`)

- Name `MARSLINK-` + the first 8 letters and digits of the device key. A daemon that starts
  removes any `MARSLINK-*` output left by one that died (`Hyprland::sweep`).
- Order (a new output takes the lowest free workspace, 1-5, so the rule comes first): the
  workspace rule first (`hl.workspace_rule` 91-99, `default = true`, its handle kept in the Lua
  global `mars_link_displays[NAME]` so it can be disabled), then the monitor rule, then
  `hyprctl output create headless NAME` (`MARSLINK-...`: mars-ui dresses a headless output
  with a wallpaper and bar only under that prefix), wait until `j/monitors all` lists it, the monitor rule
  again. Going: `hyprctl output remove`, then the workspace rule disabled. Hyprland moves the
  windows on it to another screen. A test (`hyprland.rs`) checks the order against a fake
  hyprctl.
- Mode: the device's px as it is turned now, `@60`, `transform = 0`, `bitdepth = 8`. Scale:
  `density / 160` (Android's own dp, so the desktop on it is as big as the device's own UI),
  clamped to 1..4, moved to the nearest k/120 that gives whole logical pixels both ways (what
  Hyprland accepts without picking its own). A side above `LARGEST_SIDE_PX` (4096, the
  encoder's limit) refuses the display ("larger than the encoder takes"); the pointer still
  takes up to 16384. A turn sends a new `mars.display`: the output is
  re-moded and a new stream started at once with a keyframe; a move in Settings > Arrangement
  (`PlacePointers`) re-places it.
- Position: from the device's place in Arrangement (sized by its physical size, which is not
  the output's logical size): the side away from the nearest screen keeps its edge (right of a
  screen: top-left stays; left: right edge stays; above: bottom edge stays), then it is pushed
  further out past anything it would cover; once pushed off its place it is also pushed past
  the places of the other devices (`Session::set_devices` / `placed`), so it never lands on a
  device chained beyond it. An output that fits its place keeps it even when it is larger than
  the place and covers part of a device placed against it: the pointer maps that device's
  stretch onto the output's side in proportion (pointer CONTEXT.md, `chain.rs`). Unplaced:
  right of the rightmost screen, pushed further right past any screen or device place it would
  cover. The other places come in device key order, so an unchanged set is no new placement.
- Hyprland's `configreloaded` (socket2) wipes eval'd rules: each live session shows its plan
  again (idempotent).
- Lifecycle: `start` → `starting` (packet `start`), `ready` → `on` (the stream opens), link
  lost → `paused` (stream dropped, output kept) → back within `GRACE` (30 s): `starting` and
  `start` again; else off. `starting` longer than `OPEN_LIMIT` (2 min) → off. A stream ending
  with "the screen changed size" reopens; "went away" (the output removed by someone) or any
  other failure turns it off with the reason. Every off removes the output.
- While a device is a display, pointer sharing treats it as unplaced (`Board::set_output`,
  `pointer_place`): the pointer reaches it as a real output instead. `Session::output_rect`
  (the plan's position and logical size, `None` while off) goes to the board, so a device
  placed beside it gets its barrier on the output and the way back lands on the output.

## The stream (`stream/`, `pump.rs`)

One thread per stream (`Stream::start`; dropping it only signals the thread, never joins:
the daemon is a current-thread runtime). It polls the Wayland socket and an eventfd (woken by
commands and by the encoder's output), 50 ms tick.

- Capture: `ext-image-copy-capture-v1` on the output's `ext_output_image_capture_source`, with
  `paint_cursors` (the cursor is drawn into the frames). A frame is asked for only when the
  pump wants one; Hyprland answers when the screen changed (the first one at once), so an idle
  screen costs nothing (wlr-screencopy rendered 60 frames/s of nothing).
- Buffers, 4 slots, the last captured one never reused while it may be repainted:
  - GPU (preferred): gbm buffers on the render node of the session's `dmabuf_device`, format
    and modifier both offered by Hyprland and importable by `vapostproc` (its sink caps after
    opening; on this laptop only `0x0100000000000009`, Intel tile 4: no linear RGB), handed to
    Hyprland through linux-dmabuf `create_immed` and to GStreamer as one dmabuf memory per slot
    with a `VideoMeta`. XRGB8888 is announced to GStreamer as AR24: the list has no XR24 and
    the conversion ignores alpha.
  - Shared memory (fallback when the dma-buf route is missing): memfd + `wl_shm`, mapped once,
    converted on the CPU. Measured on 2800x1752: `vapostproc` from system memory 200 ms/frame,
    `videoconvert` to NV12 + upload ~35 ms/frame; so the fallback runs at ~25 frames/s.
    udmabuf (memfd as dma-buf) was tried: linear RGB isn't importable here either.
  - A slot is busy while any GStreamer buffer made from it lives: each pushed buffer carries a
    `ParentBufferMeta` holding a token; the slot counts the token's references.
- Encode (`encoder.rs`): `appsrc ! vapostproc ! NV12 VAMemory ! vah264enc ! h264 high,
  byte-stream, au ! appsink`. VBR 20 Mb/s max at 60 % target, GOP 1024, no B-frames, 1
  reference, target-usage 7, `aud=false` (AUDs broke iHD's P-frames). A keyframe is a
  `ForceKeyUnit` (all headers) sent before the buffer. The encoder's output PTS carries a
  1000 h offset, so the capture time travels in a FIFO beside it. Measured (GPU path, all-zero
  2800x1752): push to output 6-8 ms, the first 25 ms; the pipeline opens in under 0.5 s.
  `tests/encoder_on_gpu.rs` and `tests/dmabuf_on_gpu.rs` are `#[ignore]`d (they need the GPU):
  `cargo test --release -p mars-link-display --features laptop -- --ignored --test-threads 1`.
- Pump (`pump.rs`, pure): nothing is captured before the device says `ready`; at most
  `MOST_FRAMES_IN_FLIGHT` (4) frames unacknowledged, at most 2 in the encoder. A frame that
  finishes when the window is full, or that the link's bulk lane refuses (`Lane::try_send`:
  full), is dropped, never queued, and the last picture is encoded again as a keyframe once
  there is room. A device silent for `ACK_STALL` (2 s) with frames out gets a full picture
  again; a keyframe at least every `KEYFRAME_EVERY` (3 s) while the screen changes.
- Frames go through the core's bulk lane (drained only when the normal queue is empty), so
  acks, input and every other packet pass them; the daemon refreshes each device's lane every
  second and on `DevicesChanged`, so frames follow the cable.
- Input (`touch.rs`, pure; `stream/pointing.rs`): `zwlr_virtual_pointer_v1` made with the
  output (`create_virtual_pointer_with_output`, v2), `motion_absolute` over the output's px.
  One finger: the pointer goes where it lands; a tap clicks; moving past `TAP_SLOP` (1.2 % of
  the picture) or holding `PRESS_AFTER` (150 ms) presses and drags from the landing spot. Two
  fingers scroll (finger axis source, content follows the fingers, logical px of the output);
  a two-finger tap under 300 ms right-clicks. A pen presses at once. Mouse buttons from the
  mask; wheel as discrete steps (15 px each). Every press, release, scroll and wheel goes out
  after a move to the last spot (the shared cursor may have left the output since: a click
  would land wherever it is). A stream that ends lets go of a held drag or mouse button there
  (`Gestures::stop`, then a frame).
- Pen (`pen.rs`, pure; `stream/stylus.rs`): a uinput tablet per stream (made with it, so libinput
  has opened it before the first stroke), named `mars-link pen MARSLINK-...` (direct, ABS_X/Y over
  the output's px at about the device's units/mm, pressure 0..4095, a distance axis held at 0,
  tilt ±90°, pen, eraser, touch and two side buttons). Hyprland binds it to the output by
  `hl.device({ name = "mars-link-pen-marslink-...", output })`, shown with the screen and again on
  every config reload; a failing rule only logs. An input with a `pen` goes to it and lets go of
  any finger gesture under way; with no uinput (the device couldn't be made) the old fields drive
  the virtual pointer as before. Tilt: Android's lean and direction (where the tip points) become
  the kernel's two angles (where the top leans, `tilts`), capped at 89° (a flat pen has no
  direction to share out). libinput decides contact from pressure alone (5 % of the range down, 1
  % up) and guesses a resting offset for a pen with no distance axis; the app says outright when
  the pen touches, so a touch maps onto 5..100 % (`CONTACT_FLOOR`) and the distance axis turns the
  guessing off. A pen that comes near is reported near at pressure 0 before it presses.

## Not supported

- The cursor is drawn into the frames (paint_cursors).

## Live trial tools

`examples/capture_probe.rs OUTPUT WxH DENSITY SECONDS FILE.h264` runs one stream against an
output that already exists, acknowledges every frame itself and writes the access units to a
file (`ffprobe -count_frames` it). It captures a screen, so run it only when someone is watching.

## Tests

Unit tests per file (mode and scale math, placement, frame records, pump congestion, gestures,
hyprctl order with a fake), `tests/session.rs` (the lifecycle against fake screens and
streams: start, ready, link loss and grace, the link back, never opened, a turn, a move, the
device closing it, a stream failing), and the two GPU tests above. `../daemon/tests/displays.rs`
covers the D-Bus side under `--state`.
