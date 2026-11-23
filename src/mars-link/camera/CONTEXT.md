# mars-link-camera

A linked phone or tablet camera as the laptop's webcam. The device encodes H.264 and sends each
access unit over the link; the laptop daemon (`../daemon`, `cameras/`) passes them to the
mars-camera monitor (`src/mars-camera` in the dotfiles), which decodes them into the one camera
apps see and switches sources behind it. The device's camera runs only while an app reads the
camera and the device is the chosen source: the monitor says so with `want`.

This crate is the wire only, with no dependencies, so the Android crate (`../android`) can use
`record` and `packets` too: `packets.rs` (names and the start numbers), `record.rs` (the
device's frames), `feed.rs` (the monitor's socket). The actor that joins them is the daemon's.

## Contract

### Packets (JSON, laptop and app)

- laptop → device `mars.camera.start {lens: "back"|"front", width: 1920, height: 1080, fps: 30}`:
  sent on the monitor's `want` on, again with a new lens when `SetCameraSource` changes it, and
  again when a wanted device links again.
- laptop → device `mars.camera.stop {}`: on `want` off, when the feed closes, when the device's
  camera stops being offerable.
- laptop → device `mars.camera.keyframe {}`: the monitor asked (start, decoder error, gap), or the
  daemon dropped a frame because the feed was full.
- laptop → device `mars.camera.ack {frame}`: every 15th frame received since the start, with that
  record's frame number (lets the device see its backlog).
- device → laptop `mars.camera.state {state: "idle"|"streaming"|"allow"|"denied"|"busy",
  lenses: [...]}`: when a link opens and on every change. "allow" means the in-use Allow tap is
  waited for, as for the microphone. Empty `lenses` = no camera to offer.
- Capabilities: the daemon answers with `mars.camera.state` incoming and start, stop, keyframe,
  ack outgoing. Frames are records, never a packet.

### Frames (binary, device → laptop, `record.rs`)

A link message whose first byte is 4 (0 a file chunk, 1 the core's own, 2 a display frame,
3 audio, `{` a packet). Big-endian, on the live lane; on overflow the device drops until the
next keyframe and asks its encoder for one.

| bytes | field |
|---|---|
| 0 | 4 |
| 1 | flags: bit 0 keyframe |
| 2..4 | rotation (u16), degrees clockwise to upright |
| 4..8 | frame number (u32) |
| 8..16 | captured at (u64, µs, the device's clock) |
| 16.. | one H.264 access unit, Annex B |

### Feed socket (daemon ⇄ monitor, `feed.rs`)

`$XDG_RUNTIME_DIR/mars-camera/feed`, `AF_UNIX` stream; the monitor listens, the daemon connects.
Each message: u32 LE length (type byte + payload), u8 type, payload. Messages over 16 MiB or of
length 0 close the feed.

| type | way | payload |
|---|---|---|
| 1 offer | daemon → monitor | utf-8 `key\tname\tlenses` (lenses comma-separated; control characters in the name become spaces) |
| 2 gone | daemon → monitor | utf-8 key: unlinked, or no camera any more |
| 3 use | daemon → monitor | utf-8 key, "" = the laptop camera; the monitor keeps it |
| 4 frame | daemon → monitor | u8 flags, u16 LE rotation, u64 LE capture µs, one access unit |
| 5 want | monitor → daemon | u8 on/off, utf-8 key |
| 6 keyframe | monitor → daemon | utf-8 key |
| 7 state | monitor → daemon | utf-8 `source\tshowing` (showing: the key on screen now, "" for the laptop) |

Frames carry no key: the daemon forwards only frames from a device it has started (wanted on).

### D-Bus (`org.mars.Link1`, the daemon's)

- `Cameras() -> a(sssas)`: one row per linked device whose app told lenses: key, state, detail,
  lenses. State: `off` (no feed: mars-camera isn't running, or `--state` without a test feed;
  detail says which), `allow`, `denied`, `busy` (as the device tells, with a sentence),
  `starting` (started, not on screen yet: the panel shows "Switching…"), `on` (the monitor's
  `showing` is this key), `ready`.
- `CameraSource() -> (ss)`: the source (from the monitor's `state`, or the last set here) and
  its lens ("" for the laptop; the device's default when none was picked: back, else the first).
- `SetCameraSource(s device, s lens)`: sends `use`; a non-empty lens is kept per device in
  `camera.json` and used for the next start (a running device restarts with it). Refused with
  words: off in this mode, mars-camera isn't running, a lens that isn't back/front or that the
  device lacks; a device that isn't a key is invalid arguments.
- `CamerasChanged()` on every change of a row or of the source.

## The daemon's actor (`../daemon/src/cameras/`)

- `mod.rs`: one task owning the devices (key → name, told state and lenses, what was offered,
  the lens started), the keys the monitor wants, the source and what shows. Every change runs
  `follow`: offers, `gone`s, starts and stops are whatever differs from what was last sent. A
  device that unlinks is forgotten here and must tell its state again on the next link; the
  monitor's `want` is kept, so a wanted device that comes back is started again.
- `monitor.rs`: one connection: a reader task (parses, posts to the actor) and a writer task
  (control messages first, then frames from a queue of 30; a full queue drops the frame, asks the
  device for a keyframe and forwards nothing until one comes). A closed feed (either task) stops
  every started device, forgets the offers and `want`s, and reconnects at once, then 1 s
  doubling to 30 s while a device has a camera to offer; with none, no timer at all. On reconnect
  every device is offered again.
- `device.rs`: one device's state and its row; pure, unit-tested.

## Tests

Unit tests: `record.rs` and `feed.rs` (every message both ways, split reads, bad lengths),
`../daemon/src/cameras/device.rs` (default lens, rows, the ack count). The end-to-end test is
`../daemon/tests/camera.rs` (`../daemon/CONTEXT.md`, "Tests").
