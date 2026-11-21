# mars-link-audio

A linked phone or tablet's speaker as one more sound output of the laptop, and its microphone
as one more input, in any mix: play on one device, on several at once in step, on the laptop
and devices together; record from any device's mic while the sound plays elsewhere.

Only `record` and `packets` build without the `laptop` feature (default on): the Android crate
(`../android`) uses them to route audio records.

## Contract

### PipeWire (laptop)

While a device is linked and its app has the feature, the laptop has two nodes for it:

- `mars-link.speaker.<KEY8>` (`Audio/Sink`, "<device name> Speaker"), stereo 48 kHz.
- `mars-link.microphone.<KEY8>` (`Audio/Source`, "<device name> Microphone"), mono 48 kHz.

`KEY8` is the first 8 letters and digits of the device key; `mars-link.device` on both is the
whole key. `priority.session` and `priority.driver` are 1, so WirePlumber never picks one as
the default by itself. Apps, the Sound panel and pavucontrol list them like any other device.

`mars-link.together` (`Audio/Sink`, the description the shell gives) is PipeWire's
combine-stream over the outputs picked with `SetTogether`: any sinks, the laptop's own
included. Its members change in place (on-demand streams), so a player on it is never paused by
a change.

### D-Bus (`org.mars.Link1`)

- `Sound() -> a(ssssss)`: one row per linked device whose app has audio: key, name, speaker
  node name ("" while there is none), speaker state, microphone node name, microphone state.
  - Speaker: `off` (no node: PipeWire isn't reachable, or the laptop runs with `--state`),
    `ready`, `playing`, `allow` (the device waits for its person to tap Allow).
  - Microphone: `off`, `ready`, `starting` (something records; the device was asked),
    `recording` (the device's mic is open for the laptop), `allow`, `denied` (the app may not
    use the mic), `busy` (another app on the device holds the mic: the laptop hears silence).
- `SoundChanged()` on every change of a row or of the together output.
- `Together() -> (ass)`: the picked sinks (node names) and the description.
- `SetTogether(as sinks, s description)`: two or more sinks make or change the together output;
  fewer remove it. Kept in `sound.json` in the state folder.

### Packets (JSON, laptop and app; names in `packets.rs`)

- Capabilities: an app that can play lists `mars.audio.speaker` (the records below, never a
  packet) and `mars.audio.microphone` in `incomingCapabilities`, and `mars.audio.state` in
  `outgoingCapabilities`.
- laptop → device `mars.audio.microphone {"on": bool}`: open or close the mic for the laptop.
  Sent when something starts recording from the device's node, and `false` once nothing has
  recorded for 2 s.
- device → laptop `mars.audio.state {"speaker", "microphone", "outputLatencyMs"}`: on every
  change and when a link opens. `speaker`: `idle`, `playing`, `allow`; `microphone`: `idle`,
  `recording`, `allow`, `denied`, `busy`; `outputLatencyMs`: the device's own output latency
  as measured (written to heard) plus 30 ms for decoding, 0 while unknown. Without that margin
  a Tab S10+ on the cable (25 ms budget, 150 ms output) kept 5 ms in hand and starved ~10
  times a second. The app's Opus decoder (MediaCodec, Codec2) ignores input timestamps and
  counts its own from the first packet, so the app keeps each packet's play-at itself, in
  order, and queues packets the decoder has no room for instead of dropping them (a drop put
  every later block ~10 ms late, and after a few seconds all of them were too late to play).

### Records (binary, `record.rs`)

A link message's first byte says what it is (0 a file chunk, 1 the core's own, 2 a display
frame, `{` a JSON packet); 3 is audio, and the second byte the kind. Big-endian. Clocks are
each side's CLOCK_MONOTONIC in ns (Android: `System.nanoTime()`, `AudioTimestamp.nanoTime`).

| kind | way | bytes 2.. |
|---|---|---|
| 0 speaker | laptop → device | stream (u32), sequence (u32), play at (u64, device clock), one Opus packet: 48 kHz stereo, 10 ms |
| 1 microphone | device → laptop | stream (u32), sequence (u32), one Opus packet: 48 kHz mono, any frame size |
| 2 clock ping | laptop → device | laptop time sent (u64) |
| 3 clock pong | device → laptop | the ping's laptop time (u64), device time on arrival (u64) |

- `stream` changes whenever the sender's encoder starts afresh (after a quiet spell, a new
  link): the receiver starts a new decoder. `sequence` is 0, 1, 2 ... within a stream; a gap is
  a packet the sender dropped.
- Play at: when the packet's first decoded sample must be heard, on the device's clock. The
  laptop has already taken the encoder's lookahead out: the device decodes with no pre-skip
  (OpusHead pre-skip 0, codec delay 0) and plays every decoded sample.
- A pong is sent by the app's Rust side the moment the ping arrives (`pong_for`), never by
  Kotlin. Audio records ride the core's live lane on both ends (`NodeHandle::live_lane`,
  `../core/CONTEXT.md`): ahead of every other message, never waiting; full means dropped.

## The laptop's nodes (`node/node.c`, `node.rs`, `wire.rs`)

Each node is its own process: `mars-link audio-node speaker|microphone NAME DESCRIPTION KEY`,
the daemon's own binary running the C in `node/node.c` (built into it by `build.rs` with `cc`,
against libpipewire and libopus through pkg-config). Its link to the daemon is a SEQPACKET
socket as stdin, one message per packet (`wire.rs`, little-endian), never waited on (full means
dropped). It dies with the daemon (PR_SET_PDEATHSIG, and the socket closing), and PipeWire
removes its node with it. The daemon makes it again 2 s after it ends (a PipeWire restart).

Why a C node and not GStreamer's `pipewiresrc`/`pipewiresink` (the display's route): bindgen
needs clang (absent), so pipewire-rs can't build, and the GStreamer elements can't do three
things this needs: report the node's latency, tell the exact graph time of each cycle, and
drive PipeWire's adaptive resampler. `pw_stream` does all three in a few hundred lines.

- Speaker (`pw_stream` input, `Audio/Sink`, F32 stereo 48 kHz, RT process): every 480 frames
  become one Opus packet (RESTRICTED_LOWDELAY, 128 kb/s, 2.5 ms lookahead), sent with the
  laptop time its first decoded sample stands for: the cycle's `pw_time.now` plus its place in
  the cycle, minus the lookahead. The laptop's own speakers get the same samples in the same
  cycle, so the same time base lines them up.
- Quiet: 2 s of digital silence, or the stream leaving STREAMING (the player paused, the node
  idle), sends `Q` and stops encoding; the first sound after sends `A` and the encoder starts
  afresh (a new `stream` on the wire). Nothing is encoded, sent or pinged while quiet.
- Latency: the playback latency is a `Latency` param with direction INPUT on the input stream
  (`pw_stream_update_params`; an OUTPUT one is refused as "locked", ProcessLatency and the
  audioconvert latency offset don't reach players). Measured in a private PipeWire: a player's
  `pw_time.delay` shows it (100 ms, then 60 ms after a change). Set when the stream connects and
  on every `L`. Players use it for A/V sync; combine-stream for its delays.
- Microphone (`pw_stream` output, `Audio/Source`, F32 mono): packets from the device are
  decoded (Opus PLC for up to 5 lost ones, a new decoder per `stream`) into a 1.4 s ring;
  the RT process waits until the ring holds the target (`T`: 50 ms over the network, 30 ms
  over the cable, also reported as the capture latency), then keeps it there with a DLL on the
  fill driving `pw_stream_set_rate` (error = fill − target: a larger rate asks for fewer
  frames per cycle). Underrun: silence and wait for the target again. More than 4 targets
  queued: skip to the target. Measured in a private PipeWire: a device clock 0.5 % slow or fast
  for 16 s plays with no glitch (without the DLL: one every 7.5 s); a lost packet in 50 too.
- `R` when the stream starts streaming (something records from the node), `I` when it stops;
  `O` once connected (the node exists, its latency is set).
- CPU, measured: speaker playing 0.7 % of one core (encode included), 0 when idle.

## Sync (`clock.rs`, `speaker.rs`, the daemon's `sound/`)

- Clock: while a speaker sounds, a ping every 50 ms for its first second, then every 250 ms.
  Each pong gives an offset (device time − the trip's laptop midpoint) and a round trip. The
  estimate is the median offset of the last 16 whose trip is within half the fastest (at least
  1 ms) of it: lopsided slow trips drop out, drift is followed within 4 s (tests: 100 ppm
  followed to < 0.5 ms).
- Play at = the node's heard-at + the speaker's latency + the offset. Packets wait (10 at most)
  until the first pong. All devices get times from one laptop clock, so they play in step to
  within their offset errors (a few ms on Wi-Fi with a fast trip); the device holds its output
  to those times (`../android`, the app's CONTEXT).
- Latency per device = the transport's budget (network 60 ms, cable 25 ms) + the device's
  `outputLatencyMs` (40 ms until told), changed only when it moves 5 ms or more.
- Microphone: asked `on` when its node starts streaming, `off` 2 s after it stops.

## Together (`together.rs`, the daemon's `sound/together.rs`)

A `pipewire -c $XDG_RUNTIME_DIR/mars-link/together.conf` child (dies with the daemon) running
combine-stream as `mars-link.together` with `combine.latency-compensate` and
`combine.on-demand-streams`: each member is a key `combine.on-demand-stream.<sink>` on the
together node in the `default` metadata (`pw-metadata`), valued `{ target.object = <sink>
node.dont-reconnect = true }`; so members change without remaking the output (WirePlumber
pauses players whose sink goes away). `node.dont-reconnect` keeps a member whose sink left from
falling onto the default sink; a device's speaker coming back (`O`) deletes its key and sets it
again. Setting the same key over a live member only retargets it: WirePlumber links the new
target and keeps the old link (seen live 2026-11-21: the phone's member also played into the
laptop's output; deleting and setting the key left only the phone's link). Member
streams carry `node.link-group = mars-link.together` (the shell hides grouped streams). The
node is found by its client's `pipewire.sec.pid`. A new description remakes the output only
when nothing plays into it; otherwise it shows from the next time it is made. Under the
default stream rules combine-stream would join every sink, so the rules match nothing.

## Tests

Unit tests per file (records, the node's wire, clock offsets, the feed's times and waiting,
latency, the together config and member keys). `../daemon/tests/sound.rs`: under `--state`
(PipeWire never touched) a device with sound is listed `off`/`off` and `SetTogether` refused;
an `#[ignore]`d one runs its own PipeWire and WirePlumber in a temporary folder
(`MARS_LINK_PIPEWIRE`, `cargo test --release -p mars-link --test sound -- --ignored`): the
nodes appear with their names and descriptions, a tone played into the speaker reaches the
device as records whose play-at leads the device clock by about the latency, recording from
the microphone asks the device and releases it 2 s after, and the together output is made
with two members and removed.
