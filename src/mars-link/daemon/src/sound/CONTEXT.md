# Sound (`sound/`)

A device's speaker and microphone as PipeWire nodes, and the together output (`../../../audio`, its
CONTEXT.md has the contract, the node process, the sync and the measurements). `Sound` is a
handle to one actor task that owns every device's `DeviceSound` (its two node processes, clock,
speaker feed, live lane, microphone use) and the together output; `features.rs` hands it the
capabilities, `mars.audio.state` and every audio record (before the JSON parse), `bus.rs` its
three methods. The actor sleeps until the next ping, microphone release, node restart or
unlinked device's end, so nothing ticks while nothing plays.

- Nodes exist while the device is linked and its capabilities list the feature, the speaker
  only while its Sound button is on (`sound/speakers.rs`); a device that drops its link keeps
  them 10 s (a link moving networks never blinks the outputs away, which
  would pause players), then they go and its row with them.
- `mars-link audio-node ...` (the same binary, `main.rs`) is the node process. Under `--state`
  nothing touches PipeWire unless `MARS_LINK_PIPEWIRE` names a private PipeWire's runtime
  folder (tests): then every node, the together child, `pw-dump` and `pw-metadata` get
  `PIPEWIRE_RUNTIME_DIR` set to it and `PIPEWIRE_REMOTE` removed.
- The together output's picks are `sound.json` in the state folder (0600), its config
  `$XDG_RUNTIME_DIR/mars-link/together.conf`.
- Sound buttons (`sound/speakers.rs`): `speakers.json` in the state folder (0600); the node's
  first `O` after `SetSpeaker` on or a link moves sound (`../../../audio` CONTEXT.md, "Sound buttons").
- The one microphone (`sound/microphone.rs`): the picked input is `microphone.json` in the state
  folder (0600). The actor aims it when it starts, on `SetMicrophoneSource`, and when the picked
  device's mic node comes up while nothing records (the loopback's capture node is new after a
  PipeWire restart, and its key went with the old one). Re-picking the same source re-aims it the
  same way. A switch to a device while `mars.microphone` records is warmed first (`../../../audio`
  CONTEXT.md, "The one microphone"); the warm reader is the only timer it adds.
