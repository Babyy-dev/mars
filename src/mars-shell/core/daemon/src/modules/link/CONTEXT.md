# link (INTERFACE 3.1j)

The core half of Settings > Phones & Tablets: the devices paired with mars-link
(`src/mars-link`) and pairing a new one. The page only shows the `link` state and sends
commands.

## The service

- `org.mars.Link` on the session bus, object `/org/mars/Link`, interface `org.mars.Link1`, run
  by the user unit `mars-link.service` (Type=dbus, not bus-activated). Every call carries
  NO_AUTO_START. It may not be installed at all (a fresh machine before setup.sh built it):
  `present` is false and the acting commands answer `unavailable`.
- `Devices()` rows are `(key, name, via, last address)`. The key is the device's public key
  (base64url, 43 characters): it is the row's `id` and is never shown. `via` is "", "network"
  or "cable"; a word this module doesn't know yet counts as connected.
- `StartPairing()` answers at once with the text the QR code holds (`mars-link:1:...`, ~175
  characters, version 9 at level M); the phone's camera opens the Android app with it. It also
  raises the laptop's Wi-Fi Direct group, and when that is up (seconds later) the service sends
  `PairingCodeChanged(s)`: the same pairing, its code now with the group's address. The QR code
  is made again from it.
- Setup (installing the app on a phone that doesn't have it): `StartSetup() -> s` opens a
  short-lived Wi-Fi network and answers with the code of the pairing beside it (opened if none
  was), `StopSetup()`, `Setup() -> a{sv}` and the signal `SetupChanged(a{sv})`; the keys are in
  `src/mars-link/daemon/CONTEXT.md` ("D-Bus") and arrive as `setup.rs`'s `SetupStatus`. The
  service keeps that pairing open while setup runs: a window that ends is opened again and
  comes as `PairingCodeChanged`, not `PairingEnded`.
- After the code is scanned the service sends `PairingRequest(name, key, model, screen)` and
  waits for `AnswerPairing(b)`; `PairingEnded` follows any end (paired, declined, timed out,
  cancelled, the device gone). `screen` is the `Pointers` row's shape part, as a struct
  `(uuuddaua(iiii)a(siiiis))`, all zero from an app that sent none; it becomes `asking`'s
  size and shape through arrangement's `device_screen` (the same conversion as 3.1h's
  devices). A service from before 2026-11-21 sends `(ss)`: both are read.
  `PairingClosesAt() -> t` (unix seconds) gives the countdown, asked with every new code: a
  setup's window that ends is opened again, so the time moves with it.
- Why a pairing ended is worked out here, since the service only says that it ended: our own
  answer decides "paired"/"declined" (AnswerPairing true and false; true with false back means
  the device was gone: "failed"); `PairingEnded` with nobody asking is "expired", with an
  unanswered device "failed" (the service ends a window when the asking device closes its
  connection). `PairingEnded` while our answer is on its way is left to the answer: the signal
  and the reply race.
  `Pinged` is ignored here: mars-link shows its own notification for it.
- Signals are matched by interface and path and taken only from the name's current owner, so
  a restarted service (new unique name) is followed through `NameOwnerChanged`, which also
  ends any pairing that was open.

## Pairing belongs to the Settings window

- Only a pairing this core opened is shown, answered or called off; a request during a pairing
  opened elsewhere (mars-link's own command line) is left to whoever opened it.
- The page sends `link.cancel` when it stops showing, and the settings module tells `link.cancel`
  whenever it finds no Settings window (with the theme and arrangement trials), so a code is
  never left open behind a closed window.
- Called off while `StartPairing` is still running, the pairing is closed as soon as the service
  answers (a generation number tells the late answer apart).
- `PairingEnded` while the code is still being made is ignored: it can only be about an older
  pairing. A new code redraws only the pairing it came for (the generation number again).
- `link.setup` is `link.pair` with the setup network: the pairing it opens (or the one already
  open) belongs to this core, so the phone that pairs from the setup page is asked about here.
  The setup itself is shown whoever started it, but only one this core opened is closed by
  `link.cancel` (and so by the Settings window going away). A late `StartSetup` answer after it
  was called off stops setup and pairing again.
- The setup's Wi-Fi QR code is made only when its text changes (a new network); progress
  updates (up to 4 a second during a download) reuse the rows.

## Sound (sound.rs)

The same service gives each linked device whose app has audio a speaker and a microphone node
in PipeWire (`src/mars-link/audio/CONTEXT.md`). This module only reads and relays;
the nodes themselves are listed by `audio` like any other. It sits here, not in `audio`,
because everything about the D-Bus name, its owner and its signals is already here, and `audio`
has no bus at all.

- Topic `link.sound`: `{present, nodes, together}`. `nodes` is keyed by node name (the key
  `audio.sinks` and `audio.sources` rows carry as `name`), each `{kind, device, name, note,
  trouble}`; the Sound panel looks a row up there. `note` is the short subtitle for a state that
  needs the person (`allow`: "Tap Allow on NAME"; a microphone `starting`, `busy`, `denied`);
  `trouble` makes it an error line. A state with nothing to say has an empty note, and a row
  whose node name is "" lists nothing. `together` is `{sinks, description}` or null: fewer than
  two sinks is no together output, whatever the service says.
- `Sound()` and `Together()` are read at start, after every `SoundChanged` and on a new owner
  (which empties the topic first). Reads are numbered like the devices' and an older answer never
  replaces a newer one.
- `link.together {sinks, description}` calls `SetTogether` (a command that acts: refused in the
  dev profile and observe mode) and shows what the service then reports. The service keeps the
  list; the panel keeps the person's own picks while its page is open, because one pick is no
  together output and the service drops it.

## Tests

`tests/link.rs` against a stand-in `org.mars.Link` (`tests/common/link.rs`) on a private bus.
Never against the real service: `StartPairing` raises a system Wi-Fi group, `StartSetup` takes
the Wi-Fi card for an access point, and `Forget` unpairs a real phone.
