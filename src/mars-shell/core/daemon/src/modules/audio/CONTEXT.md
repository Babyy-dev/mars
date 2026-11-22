# audio

`audio` (INTERFACE 3.9): the default output and input with their volumes and mutes, the devices
to pick from and the apps playing, as shared/audio.py, the Sound panel and the bar read them
today. It reads through one PipeWire client of its own (`pw.rs`, the native protocol in pure
Rust), the reader INTERFACE question 4's spike chose (Python, Rust, WirePlumber and wpctl all
agreed on the numbers).

## Writes (mixer.rs)

`audio.set`, `audio.nudge`, `audio.toggle_mute` and `audio.default` run `wpctl` (`set-volume`,
`set-mute`, `set-default` on the node's id), so the reader stays read-only. wpctl's volume is
mixer-api's cubic one, the scale the reader shows. `audio.default` names a node, as the Python's
set-default-configured-node-name did; wpctl takes an id and stores that node's name, which is
the same thing.

A write is shown at once, before PipeWire echoes it (shared/audio.py's `pending`): the value set
covers the node's level until the reader sees it come back (within 1e-3) or 0.5 s pass, when the
topics are published again. So a key held down steps from where the last press put it.
`toggle_mute` and `nudge` work from the shown level, as the Python's `volume()` did. `nudge` stops
at the device's `loudest` (1.53 with "Allow Above 100%" on, else 1.0) and never pulls a louder
level down to it. Up from muted
doesn't unmute here: the Sound panel and the OSD send `mute: false` themselves, as today.

Commands answer `unavailable` while PipeWire isn't there (the Python did nothing), `not_found`
without a default output or input. While the reader is listing new nodes (a chain just started)
they wait in the mailbox: answered then, they were `unavailable` for a moment after every
structural change, which dropped a click made right after a preset.

## Apps and their outputs (mixer.rs)

- Recording apps (`Stream/Input/Audio`) are bound too and listed in `audio.recording`; a stream
  that captures an output's monitor (`stream.capture.sink`, cava's) isn't an app using the mic.
- An app's output or mic is WirePlumber's `target.object` in the "default" metadata, keyed by the
  stream's id: `audio.route` writes it with `pw-metadata` (no `to`: deleted, the app follows the
  default again). WirePlumber's restore-stream remembers it per app. The value can be a node name
  or an `object.serial` (pavucontrol's); both read back as the node name.
- `wpctl set-volume` sets every channel to one level, which would undo a balance. So an app's
  balance and every volume write to an app with one are `pw-cli set-param <node> Props
  { channelVolumes }` (cubed, as the cubic scale is). The shown volume is still the first
  channel's. An output's balance is not done this way: volume keys would undo it, so it's a gain
  per side at the end of the effects chain (below).

## Effects (effects/)

The Sound panel's tuning replaced EasyEffects (hand-installed, never in packages.txt, and it
exited for good whenever PipeWire restarted). Measured on a private PipeWire at 48 kHz: the Warm
chain is ~15 MB and ~1.5 % of one core while playing, 0 % with nothing playing; EasyEffects was
134 MB and 5.4 %; the same chain with LSP plugins 50 MB and 3.4-4.8 %.

- Each side (the default output, stereo; the default microphone, mono) is a WirePlumber 0.5
  smart filter chain of two parts, each its own `pipewire -c $XDG_STATE_HOME/mars/sound/<i>.conf`
  run by `mars-sound-chain@<i>.service` (PartOf pipewire, so they restart with it). Core writes
  the files and runs `systemctl --user start|restart|stop`.
  - The front, `@output` / `@input` (node `mars-sound.output|input`), is a plain loopback with
    `filter.smart.target` = the device's `node.name`. Apps play to it or record from it. It stays
    up for good: when the default device changes it is aimed at the new one through the `filters`
    metadata (`filter.smart.target`, which wins over the node's props) and its file is rewritten
    for the next start. Its unit is only ever restarted when no front file existed.
  - The effects, `@output-a|b` / `@input-a|b`, are a filter-chain (only switched-on effects in the
    graph) placed behind the front (`filter.smart.after = [ front ]`), both slots under one
    `filter.smart.name`, so WirePlumber never routes through both (get_filter_target skips a filter
    of the same name). Slots start switched off (`filter.smart.disabled = true` in their props), so
    apps never land on them.
  - `@input-hear`: "hear yourself", a loopback from the mic front to the default output.
- The rule everything here follows: never remove a sink that a player's stream still leads into.
  WirePlumber (0.5.19, `linking/mpris-pause.lua`, setting `linking.pause-playback`, on by default)
  sends MPRIS Pause to every player whose stream is linked to a sink at the moment the sink goes
  away, following links upstream through `node.link-group`s. It is meant for unplugged headphones
  and we keep it. Its link table lags: it handles a sink's removal before the link removals queued
  with it, so a slot stopped right after being switched off still counts as fed by the front, and
  the browser gets paused (measured: stopped 0-20 ms after the switch pauses, 50 ms and later
  doesn't). The pause is WirePlumber's, not the app's: `dbus-monitor` shows the Pause call.
  So: apps sit on the front, which never goes away; a slot is stopped only after it has been
  switched off and not running for `QUIET` (1 s); a slot that was never switched on was never
  linked and may be restarted at once.
- The default stays the real device (its volume, its route); WirePlumber puts the filters in
  front of an output or behind a microphone. The mic front is `targetable`.
- WirePlumber has no per-stream way past a smart filter (linking/get-filter-from-target.lua sends
  every stream aimed at the device into its filter), so "skip tuning" for one app or "raw mic"
  for one app would need another targetable filter; not built. The filter's nodes carry
  `node.link-group`, so the endpoints never offer them.
- A change that keeps the graph's shape (every slider) goes live with `pw-cli set-param <filter
  node> Props { params = [ "node:Port" value … ] }`, no gap; one that changes it (an effect or a
  band switched, added, removed, moved; a preset) needs a new process. So no node may exist only
  for some values (the equalizer's input gain is there at 0 dB too).
- A swap starts the other slot (switched off), switches it on once its node exists, then switches
  the old one off: the front's stream moves to the new chain, nothing else moves. The old slot
  then rests (`Chain::resting`) and its unit stops `QUIET` later (`Tuner::retires_at` wakes the
  loop; `QUIET_LIMIT` stops one that never goes quiet). A change that needs the resting slot
  waits for it, so structural changes less than a second apart land up to a second late; a change
  that arrives while the new slot is still starting restarts that slot in place. Only the
  `filters` metadata counts for `filter.smart.*`; the default metadata is ignored, and
  WirePlumber drops a node's keys with the node. Until the new slot is switched on the old one
  counts as the live one, so the panel never sees effects drop out.
- Nodes are told apart by `object.serial`, never by name or id alone: the model handed to
  `apply` still lists a node for a moment after its unit was stopped, and ids are reused. The
  slot that was switched on is remembered by serial, so a slot that comes back (a PipeWire
  restart, which also drops its metadata) is switched on again; `start_in` notes the serial it
  replaces so the dying node isn't taken for the new one.
- Flat (or every effect off) switches the effects off, then the front: apps move straight to the
  device (in that order, or apps would land on the effects). The slot rests and stops; the
  front stays up, switched off, ready for the next preset.
- How to check a change here (wiring alone proved nothing twice): a private rig. Its own
  `pipewire`, `wireplumber -p <profile with hardware.* disabled>` and `pipewire-pulse` under a
  short XDG_RUNTIME_DIR (socket paths over 108 bytes fail), two null sinks, a test core
  (`--profile test --dir … --modules audio`) with a `systemctl` on PATH that runs
  `pipewire -c <file>` per unit, and a real MPRIS player on it (a headless browser with
  PULSE_SERVER set, playing a looping tone). Drive it with `mars-core-ctl --dir … call
  audio.effects.*` and read `playerctl status` after each step. Passed there: presets, effects
  switched, four presets 0.2 s apart, Flat and back 0.3 s apart, hold untuned, the core
  restarted with effects on and with Flat, the default flipped between tuned devices 0.2 s
  apart. Unplugging the device in use pauses, as WirePlumber means it to.
- Plugins: PipeWire's builtins (biquads, mixer, linear, copy) and swh-plugins (LADSPA): `sc4`
  compressor (`sc4m` on a microphone), `fastLookaheadLimiter` (one side used on a microphone),
  `harmonicGen`, `gate`; noise removal is rnnoise's LADSPA (`noise-suppression-for-voice`,
  `noise_suppressor_mono`). The builtins have no compressor or limiter. The leveler is sc4m at
  8:1 with makeup; the de-esser splits at its frequency (LR4) and compresses only the top.
  A rack that needs a missing swh file isn't started (`missing` names the files).
- Gain-reduction meters can't be shown: filter-chain doesn't expose a plugin's output controls
  (sc4's "Gain reduction" is in neither Props nor PropInfo). A plugin of our own wouldn't change
  that.
- Bass and exciter are built from parts: two lowpass (or highpass) biquads pick the range,
  harmonicGen makes 2nd/3rd/4th overtones, two highpass biquads keep only what's above the range,
  and a mixer adds that layer to the dry signal. 7 MB lighter than calf's bass enhancer.
- The multiband split is a Linkwitz-Riley tree: low = LP(low_until)² then an allpass at
  high_from, middle = HP(low_until)² LP(high_from)², high = HP(low_until)² HP(high_from)². With
  every band off it sums to exactly flat (measured, ±0.00 dB at 23 tones); the low band without
  the allpass doesn't.
- The equalizer's biquads are RBJ's, which the builtins match to 0.01 dB (measured): the panel
  draws the curve that plays (the bands' shape; the input level is its own slider). Pass bands
  are two biquads (24 dB/octave).
- Tunings are saved per output `node.name` in `$XDG_STATE_HOME/mars/sound/tuning.json`, with
  the user's own presets; an output with none is Flat. A tuning's `preset` names a built-in or
  an own preset; `edited` is the rack differing from it (or the preset being gone). `order` in
  the same file is every preset's place, built-ins too; `preset_order` lists both directions'
  presets and the panel leaves out the other direction's built-ins, so `arrange` names the
  preset and the one it goes before instead of an index.
- An output's balance is a `linear` gain per side after the last effect. It is in every chain,
  at 1.0 when centred, so dragging it never changes the graph's shape; a balance alone (no
  effects) is a chain too. "Above 100%" is no gain in the chain: a device's `loudest` (1.53 or
  1.0, from `Tuning::loudest`) lets the panel's slider, the volume keys and the OSD reach it.
  Turning it off lowers a device that is above 1.0 to 1.0 at once.
- Hold to hear it untuned switches the live effects slot off (the front then goes straight to the
  device) and back on at let go. A swap switches the new slot on, so it is never left bypassed. A dev or test core has its own scratch XDG_STATE_HOME, and only a
  core that may act runs the chain.

## Connection

- Connects at start (the Python waits for the first ask; core has no reason to) and stays
  connected. Starts over 1 s after PipeWire goes away and 5 s after a failed connect.
- Nothing polls: PipeWire says when anything changes.
- Sound Settings… (pavucontrol) is gone: the panel does what it did (each app's output or mic,
  its level and balance, each output's balance, the mic apps).

## The native protocol (pw.rs, pod.rs)

- Protocol version 3. A message is a 16-byte header (object id, `opcode << 24 | size`, seq,
  n_fds) and a body that is one struct POD; a footer may follow the first POD and is ignored.
- Core is object 0, the client 1, the registry 2 (our pick); bound objects get ids from 3 on.
- The client sends its properties (`client.update_properties`) right after hello: the access
  module lets the registry speak only once it has them, and sometimes only after a few round
  trips. So an empty registry at the first sync is asked again, up to 50 times.
- What it sends, and nothing else: hello, update_properties, get_registry, sync, pong, bind,
  enum_params. It never calls set_param, set_property or anything that changes the graph.
  `tests/audio.rs` checks this through a logging proxy.
- Bound: every node but streams of other kinds (the "default" metadata may name a virtual
  source or a driver without a media class), Audio/Device devices, and the first metadata
  named "default".
- What WirePlumber's object manager did for the Python is done here: an object's info comes on
  bind and again on every change (props only when they changed; params as (id, flags) pairs
  whose serial flag flips when that param changed). A changed param is enumerated again, and the
  new set replaces the old once a core sync behind the enumeration is done. Nodes enumerate
  Props, devices Route.
- `step()` is cancel-safe (a `select!` arm): it writes and reads only through calls that either
  happened or didn't, and handles what it read without awaiting.
- The socket is found as libpipewire finds it: `PIPEWIRE_REMOTE` (default `pipewire-0`; an
  absolute path is used as is) in `PIPEWIRE_RUNTIME_DIR`, `XDG_RUNTIME_DIR` or `USERPROFILE`.
- A Choice POD reads as its default (its first value). Malformed input never panics: a POD that
  doesn't fit its buffer ends the sequence.

## What WirePlumber's APIs did (endpoints.rs)

Pure functions over the reader's model, so the goldens can feed them the Python's inputs.

- default-nodes-api: the default sink/source is the node whose `node.name` the "default"
  metadata names under `default.audio.sink` / `.source`, in a value of type
  `Spa:String:JSON` (an untyped one counts as none), searched among every node but streams: one
  of the other kind counts, a virtual source too, even a driver without a media class; a
  playing app doesn't. Each rule was checked against the Python on a private PipeWire
  (`sidebyside/compare_audio.py --private`).
- mixer-api's volume of a node: its card route's props when the node is a card's
  (`device.id` and `card.profile.device` name a route of a known device), else the node's own
  Props. The first channel's volume, on the cubic scale (mixer-api's "scale" 1, wpctl's).
  Pinned with unequal channels against the Python on a private PipeWire (tests/audio.rs).
- The cube root is glibc's `cbrt`, looked up once with dlsym (`cbrt.rs`): Rust's own is one ulp
  off for some values. Rust's is the fallback.
- Route fields carry the names WirePlumber gives them (audio_endpoints.fields() keys): scalars
  as they are, structs as lists, objects and arrays as None. Route availability 1 is
  SPA_PARAM_AVAILABILITY_no; node state 3 is running (pw_node_state: -1 error, 0 creating,
  1 suspended, 2 idle, 3 running).
- A stream of the `mars-link` process (`application.process.binary`) isn't an app: the streams
  that feed the linked devices' nodes and the "play on several" output's members are that
  daemon's own plumbing. Its sinks and sources (`mars-link.speaker.<KEY8>`,
  `mars-link.microphone.<KEY8>`, `mars-link.together`) are listed like any device, labelled with
  the device's name from the `link` module's `link.sound` topic (`nodes[NODE].name`, followed while
  connected; the ui's own merge is gone), else `node.description`; a combine-stream that runs in another process must carry `node.link-group`
  on its member streams, which hides them the same way. combine-stream also puts its own
  `node.link-group` on the combined sink, so `mars-link.together` is let through by name.
- The one microphone (`mars/.config/pipewire/mars-microphone.conf`, a loopback) is the source
  `mars.microphone`; the loopback puts `node.link-group` on it, so it is let through by name like
  `mars-link.together`. The stream `mars.microphone.warm` only keeps it open and is never shown.
- endpoints(): oldest first; a stream only while it runs; an output or input only when it is
  offered or is the default. A node with `node.link-group` is the inside of an effects chain,
  standing between the apps and the real output, so it isn't offered. A stream marked
  `mars.system-sound` (`sounds::SYSTEM_SOUND_PROPERTY`: the shell's alerts, previews, keys and
  clicks) isn't an app either: the Sound panel's System sounds rows set its level. Two outputs or inputs of
  one label get numbered.

## The views (view.rs, mod.rs)

- Glyphs: the panel's from sound/look.py (Material Design), the bar's from shared/glyphs.py.
- Percent is Python's round (half to even).
- The bar's glyph is `min(2, int(volume * 3 - 1e-9))`: int() truncates toward zero, so a sliver
  above 0 is the first glyph. The bar is null until the reader is ready, because refresh_sound
  returns early and the bar keeps what it showed.
- A section's level has `listed`: whether the default is one of the section's devices. Python
  greys the level out otherwise.
- Device row ids are the node name, stable across replugs; a second node of one name keeps its
  own row as `name#id`.
- An app row's title is what it plays when two apps of one name play.
- A playing app's icon candidates, in the order the panel tries them: the stream's own names for
  it (icon name, app id, lowercased label; the ui looks each up in its icon theme), then the icon
  of the first app `desktop::installed_apps()` finds by those names (util/CONTEXT.md, "App
  identity").
- An app row carries `pid` and `serial` (`object.serial`): the media module's hidden sources
  read `audio.streams` instead of a second reader of their own.

## Goldens and side by side

- `goldens/make_audio.py` writes `goldens/audio.jsonl`: shared/audio.py's endpoints() over
  stand-in Wp objects, the Sound panel's Section.draw / Level.show / draw_apps over recording
  stand-ins, the bar's refresh_sound. The defaults it records as None, 0 and SPA_ID_INVALID all
  mean none. What mixer-api computes from params is C and not in the goldens:
  `tests/audio.rs` and `sidebyside/compare_audio.py` pin it.
- The cube-root test values are mixer-api's answers read through the Python: channel volumes
  0.2 and 0.6 (as f32) on the private PipeWire, and this machine's speaker.
- `sidebyside/compare_audio.py --private` plays streams with pw-cat on a PipeWire with no
  session manager: the stream's ports come from `adapter.auto-port-config`, and the test links
  them by hand with pw-link. It also restarts that PipeWire to check both go not ready and come
  back.
