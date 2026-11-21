# mars-link (the laptop daemon)

Puts `mars-link-core` (see `../core/CONTEXT.md`: discovery, links, pairing, state) on the
session bus. One process per session, single instance through its D-Bus name. It adds only
what is laptop-specific: D-Bus, the network watch, the hostname, the packets it understands,
and the three ways a device reaches the laptop beside a shared network: the USB cable, the
direct Wi-Fi group, and the Bluetooth marker that tells a device to join the group.

- `main.rs`: state in `~/.local/state/mars-link` (the root helper reads the group's settings
  from there, so no `XDG_STATE_HOME`); starts the node with the hostname as the name sent to
  devices. One daemon per state folder (`single_instance.rs`, a `flock` on `daemon.lock`): a
  second one with the same identity would knock every link off, so it exits at once and the
  service's restart retries until the first is gone. `--state DIR` (tests, trials) also turns the radios off (`Radios::Off`): no USB
  switching, no group (none in pairing codes or sent over links either), no marker, no clipboard,
  nothing outside the process. `reach_and_setup` builds the reach, the setup and, with a system
  bus, the marker; the reach is followed once the bus name is ours. The service runs with the graphical
  session (`graphical-session.target`): the clipboard needs Wayland.
- `network_events.rs`: rtnetlink's link and IPv4 address groups; each change calls
  `networks_changed`. Links too: the group's script gives `ap0` its address before bringing it
  up, and the core skips interfaces that are down, so the address event alone left the group
  out until the next change.
- `bus.rs`: the D-Bus service, and the forwarding of core notices to signals. Rows are structs
  (`DeviceRow`, `PointerRow`, `ScreenRow`, `DisplayRow`, ...) that serialize as plain D-Bus
  structures, so the wire signatures are the tuples clients read (`a(ssss)`,
  `a(sssuuuddaua(iiii)a(siiiis)ss)`); a unit test pins each one.
- `packet.rs`: KDE Connect style JSON packets (`{"id", "type", "body"}`), one per link message
  (no newline framing), and `RECEIVED` / `SENT`: the packet types the daemon handles and sends.
- `features.rs`: what each packet does. `mars.capabilities` comes from the device when a link
  opens (its own `incomingCapabilities` / `outgoingCapabilities`); the answer is ours, from
  `RECEIVED` / `SENT`, and the app shows only the features both sides speak. A new feature adds
  its types there. `kdeconnect.ping`: the `Pinged` signal and a desktop notification
  (`desktop_notice.rs`: the device's name and "Ping", sent without auto-start so a test bus
  never starts a notification server). `mars.cable.plugged`: see the cable below.
- `state_files.rs`: JSON files in the state folder, written with core's `write_private_atomic`
  (0600, `NAME.new`, fsync, rename). Mutexes are taken with core's `lock` (a poisoned one is
  used as is).

## The cable (`cable.rs`, `accessory.rs`)

Android's accessory mode (AOA): the laptop asks the phone to switch (vendor control requests
51, 52 with six strings, 53), the phone comes back as 18d1:2d00 (2d01 with adb) with one bulk
pipe each way, and the app opens it. The strings: manufacturer "mars", model "link" (the app's
accessory filter matches these), and the laptop's public key as the serial, so the device knows
which laptop it is on and dials it (`open_cable`); the daemon answers (`accept_cable`).

- Which devices get switched: never every phone that charges here. A device whose USB serial was
  linked before (`cables.json`: serial → device key, still paired), or an Android device (an MTP
  or adb interface) plugged in within 15 s of a linked device's `mars.cable.plugged`.
- A cable link that ends while the device stays plugged in (the app or the daemon restarted)
  opens the accessory again and waits; the greeting before the handshake (core CONTEXT.md,
  "Cables") makes both orders work. A cable link has no heartbeat yet: an app that is stopped
  and stays stopped leaves the laptop's cable link up until something is sent.
- Hotplug through `nusb::watch_devices` (udev's netlink group, so ACLs are already set);
  devices present at start count as plugged then.
- Access: the normal-mode phone is the user's through its MTP interface (70-uaccess.rules);
  the accessory IDs through `root/etc/udev/rules.d/70-mars-link.rules`.
- `AccessoryStream`: nusb's endpoint reader and writer (16 KB transfers, 4 in flight). A flush
  ends with a zero-length packet when the data ended on a packet boundary, once per flush: the
  phone's read otherwise waits for more.

## The direct group and the marker (`reach.rs`, `group_unit.rs`, `direct_group.rs`, `marker.rs`)

- `direct_group.rs`: the group's name (`DIRECT-ml-<hostname>`, Android only joins `DIRECT-xy`
  names) and a random passphrase, made once in `group.json`. They go in every pairing code.
- `group_unit.rs`: `mars-link-group@USER.service` on the system bus (polkit lets wheel users
  start and stop their own). It runs `/etc/mars/hotspot link USER`: the hotspot's access point
  on `ap0` with the group's name and a Wi-Fi Direct element, no NAT, nothing forwarded. Never
  started while the user's hotspot runs (the card has one access point slot); the units
  conflict too.
- `marker.rs`: a BlueZ `LEAdvertisement1` (non-connectable, 200-400 ms) carrying the laptop's
  presence id as its one service UUID. Registered again on every check (BlueZ answers
  AlreadyExists when it already is), so a BlueZ restart heals itself. The adapter lookup and the
  repeat-tolerant call come from the bluetooth crate (`adapter_with`, `tolerate_repeats`).
- `reach.rs`: both are wanted while a pairing is open or a paired device has no network link;
  checked on every `DevicesChanged`, at pairing's end, and every 30 s. Never the group while the
  setup network runs: the flag and the group's start or stop share one lock, so a check can't
  start the group (whose unit would stop setup's) in the moment setup takes the card.
  `StartPairing` answers at once and only wakes the check: the code goes out without the group's
  address, and once the group's `ap0` is up the core sends `PairingCodeChanged` with it (core
  CONTEXT.md, "Pairing"), passed on as the signal, so the QR code redraws.
- `systemd.rs`: start, stop and "is it up" for system units, shared by the group and setup.

## Installing the app from the laptop (`setup/`)

A phone without the app joins a short-lived network the laptop opens and gets the app through
Android's "Sign in to network" sheet. The root half is `/etc/mars/hotspot setup USER`
(`mars-link-setup@USER.service`, see the helper's docstring for DNS and the nft table).

- `network.rs`: each run's name "mars-link setup XXXXX" (5 random hex digits) and a 12-letter
  passphrase, both fresh, so a phone that joined one never joins a stranger's on its own. They
  go to root in `setup.json` (0600, with the page's port) and to the UI as the Wi-Fi QR text
  (`WIFI:T:WPA;S:..;P:..;;`, `\ ; , : "` escaped).
- `portal.rs`: the page and the APK over HTTP on 10.42.0.1 at a port inside `LINK_PORTS` (the
  firewall already lets private addresses in; the nft table sends port 80 there). Bound with
  IP_FREEBIND before `ap0` has the address. Any Host but 10.42.0.1 gets a 302 to
  `http://10.42.0.1/` (that is what makes Android show the sheet); `/` is the page, `/mars-link.apk`
  the app (attachment). One request per connection. The page is `portal.html`, a template with
  `{{laptop}}`, `{{app}}`, `{{app_size}}` ("14.2 MB", or "" without the file) and
  `{{pairing_link}}` (the current pairing code, a `mars-link:` link the app opens), swapped
  whole when the page is redesigned. Plain HTML and CSS, nothing fetched, light or dark from
  the phone's setting. The app's version isn't shown: nothing reads it from the APK.
- The app is `$XDG_DATA_HOME/mars/link/mars-link.apk` (with `mars-link.apk.version` beside it);
  `install.sh` copies both from `../app/`, where they are committed (`../app/CONTEXT.md`), so
  every laptop has the app after a pull. Missing: `StartSetup` fails with "the app isn't
  available on this laptop".
- `mod.rs`: a run. `StartSetup` refuses while the user's hotspot runs, keeps or opens a pairing
  window (and keeps one open for as long as setup runs: a window that ends without a new pair is
  opened again, and the change goes out as `PairingCodeChanged`, not `PairingEnded`), then
  starts the unit under reach's lock (it conflicts with the group's, which systemd stops first).
  It ends when a device not paired at the start appears (paired), after 10 minutes (timeout),
  on `StopSetup` (stopped), or when the unit is gone (failed: the helper's last words in
  `detail`; the unit gets 20 s to come up). Ending stops the unit, deletes `setup.json`, gives
  the card back to reach (the group returns if wanted) and closes a pairing setup opened. The
  helper stops itself after 630 s and the unit after 11 min, for a daemon that is gone; a
  daemon that starts stops a setup unit left running.
- Progress comes from the helper's `/run/mars-link-setup/state.json` (read every second:
  "on", its detail while not, `stations`) and from the page's sends. Logged: up, a phone
  joined, the app downloaded, closed and why. Never addresses, names or user agents.

## Updating the app (`files/app_update.rs`)

The app tells its versionCode on every link: `appVersion` in its `mars.capabilities`. On each
one the daemon reads `mars-link.apk.version` (`versionCode=`, `versionName=`, `sha256=` lines;
read every time, so a new APK from a pull is pushed without a restart) and, when the device runs
a lower versionCode, hashes the APK, and only if it matches the file, sends it as an app update
(`../files` CONTEXT.md, "App updates": low priority, `app` on the offer, no notification or
`Transfers` row here). Once per version per device per run: a done or refused one is not
offered again until a newer build or a restart; a failed or canceled one is offered again on
the next link. No `appVersion` (an app from before, or the old KDE-id app, which can't be
updated to `dev.marsian.link` anyway), a version file missing or unreadable, an equal or newer
app: nothing. An app update offered to the laptop is refused. Nothing on D-Bus yet: the
`Devices` rows have no slot for it.

## Clipboard (`clipboard.rs`)

Text only, both ways: `kdeconnect.clipboard` (`content`) on every change, and
`kdeconnect.clipboard.connect` (`content`, `timestamp` in ms) when a link opens, which the other
side applies only if newer than its own change (0 means unknown and is ignored).

- Watched with `wl-paste --type text --watch`, each copy printed as one base64 line. Its first
  report is what was already copied when it started: the starting point (time unknown), not a
  change, so a restart never pushes the clipboard to the tablet.
- Copies a password manager marks (`x-kde-passwordManagerHint`) are not sent; nor is text over
  1 MiB. Contents are never logged.
- Set with `wl-copy`. The text just set comes back from the watcher and is not sent back: the
  same text as the last known is never sent.
- Android 10+ apps can't read the clipboard in the background, so the tablet sends its clipboard
  only when asked (the app's notification has "Send clipboard").

## Media control (`media/`)

Answers the tablet's "Multimedia control" screen (KDE Connect's MPRIS plugin) from the laptop's
`org.mpris.MediaPlayer2.*` players on the session bus. Protocol facts, taken from the fork's
`plugins/mpris/MprisPlugin.kt`:

- `kdeconnect.mpris.request` fields: `requestPlayerList`, `player` + `requestNowPlaying` /
  `requestVolume` (both get the same full status), `action` (Play, Pause, PlayPause, Next,
  Previous, Stop), `Seek` (relative, **microseconds**), `SetPosition` (absolute, **milliseconds**),
  `setVolume` (0-100), `setLoopStatus`, `setShuffle`, `albumArtUrl` (asks for the art, below).
- `kdeconnect.mpris` carries `playerList` (+ `supportAlbumArtPayload`, true) or one player's
  status: title, artist (artists joined), album, `isPlaying`, `can*`, `pos` and `length` in ms
  (`length` -1 when unknown), `volume` (-1 when the player has none, which greys the slider),
  `albumArtUrl` (always sent, "" for none: the app keeps the last value of a missing field),
  `loopStatus` / `shuffle` only when the player has them, `url` only if http(s).
- Album art (`art.rs`): an http(s) `mpris:artUrl` is passed on and the tablet fetches it itself.
  A `file://` one (browsers, mpv: a temporary file) is passed on with `#mtime-size` added, so a
  file rewritten in place is a new URL to the app's cache; other schemes become "". The app asks
  for a file URL with `player` + `albumArtUrl`, and gets `transferringAlbumArt: true`,
  `albumArtUrl` and `albumArt`: the file in base64 inline, since the link has no payloads. Only
  the URL that player shows now is read, only up to 4 MiB, and only PNG, JPEG, GIF or WebP.
- Player names are the MPRIS `Identity`; two with the same identity get " (2)" in bus name order.
  The app keys everything on that string, so a list change looks like removal plus addition.
  `playerctld` is left out: it mirrors another player under the same identity.
- A device is pushed updates for the players it asked about, and the list on every change, once it
  has sent any request (the app asks for the list as soon as the plugin loads). Only linked devices.
- Position never signals `PropertiesChanged`; the app extrapolates from `pos` and `isPlaying`, so
  only `Seeked` and property changes trigger a push, coalesced over 100 ms.
- `SetPosition` needs the track's `mpris:trackid` (object path, some players send a string); with
  none, the daemon seeks by the difference to `Position` instead.
- Each request runs in its own task with a 3 s limit per player call, so a hung player stalls
  nothing else. Titles and the like are never logged above debug.

## Files (`files/`, `send_command.rs`)

The daemon's side of `../files` (see its CONTEXT.md for the wire and flow control).

- Every link message goes through `FileTransfers::on_message` first (features.rs). Offers are
  accepted at once from any paired device, unless the download folder's filesystem lacks the
  total plus 64 MiB: refused with the free bytes, and a notification says so.
- Received files land in `$XDG_DOWNLOAD_DIR`, else `XDG_DOWNLOAD_DIR` from `user-dirs.dirs`,
  else `~/Downloads`, in `mars-link/`. Each is written as `.mars-link-<transfer>-<index>.part`
  and renamed with `RENAME_NOREPLACE` to its name, or "name (2).ext", "(3)" ...: never over
  another file. Unfinished parts are deleted.
- Notifications (`notices.rs`, no auto-start): a progress one (suppress-sound, `value` hint)
  once a transfer has run 2 s, every 2 s, replaced by the end: "Sent 2 photos to Tab", "Saved
  boarding-pass.pdf" with an Open default action (`xdg-open` the file, or the folder for
  several), "Couldn't send ... " with why. Canceling here just closes it. Wording in `words.rs`.
- `mars-link send [--to NAME] FILE...` (`send_command.rs`, the same binary): finds the one
  linked device (or NAME, case-insensitive, or a key prefix), calls `SendFiles`, shows progress
  on a terminal, prints the end; Ctrl+C cancels. Exit 0 sent, 1 not, 2 usage, 130 interrupted.
  `mars/.local/share/mars/bin/mars-link` carries its `learn:` line.

## Pointer and keyboard on a device (`pointers.rs`)

The board of `../pointer` (see its CONTEXT.md) behind D-Bus. `mars.display` comes from the
app when a link opens and on every change of the default display; everything in pixels of the
current rotation: `width`, `height`, `rotation` (0/90/180/270), `density` (dpi), and optional
`xdpi`, `ydpi` (physical dpi), `corners` ([top-left, top-right, bottom-right, bottom-left]
radii), `cutouts` ([{left, top, right, bottom}]), `folds` ([{orientation, left, top, right,
bottom, state}]). A body whose first four don't check out is dropped; the rest is cleaned
(pointer CONTEXT.md). The latest per device is kept in memory; `Forget` drops it. A device's
route is `cable` while its cable link is up, else `bluetooth` while the Bluetooth HID route
reaches it (below). Display, placement and `Forget` changes go on to the pointer driver
(`universal/`, its own CONTEXT.md: the capture, the cable HID, the safety nets), which arms
barriers only for placed devices whose HID route is registered.

Bluetooth (`bluetooth.rs`, the route itself is `../bluetooth`, its CONTEXT.md): started with
pointer sharing. Every second (and on each reachability
change) it tells the route which devices are linked (for its advertising) and offers each
reachable device's port to pointer sharing (`Universal::offer_port`: taken only when no port
is there, so the cable wins while plugged in; `withdraw_port` removes only its own), and emits
`PointersChanged` when reachability or the paired set changes (`Bluetooth::paired`: the devices
that own an address). Its packets go out over the link; `mars.bluetooth`
on `mars.capabilities`, `mars.bluetooth.state` / `.pair` in through `features.rs`, `Forget`
also forgets the device's Bluetooth bond.

## A device as a screen (`displays.rs`)

The extended display (`../display`, its CONTEXT.md has the contract, the capture and encode
route and the measurements). `Displays` is a handle to one actor task that owns every device's
`Session`, the hyprctl runner and the frame lanes; D-Bus, `features.rs` (capabilities, a told
screen, the `mars.display.*` packets) and `DevicesChanged` send it events. Acks and input skip
the row refresh (they come up to 120 times a second). With `--state` it refuses `SetDisplay`
and never runs hyprctl, so a test can't make an output on the session it runs in; the real
daemon removes `MARSLINK-*` outputs a dead run left, and turns every display off on exit
(SIGTERM included). Each frame goes out with `Lane::try_send` from the stream's thread; the
actor swaps in the device's current lane every second and on `DevicesChanged`. A device whose
display is on is unplaced for pointer sharing (`Pointers::set_displaying`).

## Sound (`sound/`)

A device's speaker and microphone as PipeWire nodes, and the together output (`../audio`, its
CONTEXT.md has the contract, the node process, the sync and the measurements). `Sound` is a
handle to one actor task that owns every device's `DeviceSound` (its two node processes, clock,
speaker feed, live lane, microphone use) and the together output; `features.rs` hands it the
capabilities, `mars.audio.state` and every audio record (before the JSON parse), `bus.rs` its
three methods. The actor sleeps until the next ping, microphone release, node restart or
unlinked device's end, so nothing ticks while nothing plays.

- Nodes exist while the device is linked and its capabilities list the feature; a device that
  drops its link keeps them 10 s (a link moving networks never blinks the outputs away, which
  would pause players), then they go and its row with them.
- `mars-link audio-node ...` (the same binary, `main.rs`) is the node process. Under `--state`
  nothing touches PipeWire unless `MARS_LINK_PIPEWIRE` names a private PipeWire's runtime
  folder (tests): then every node, the together child, `pw-dump` and `pw-metadata` get
  `PIPEWIRE_RUNTIME_DIR` set to it and `PIPEWIRE_REMOTE` removed.
- The together output's picks are `sound.json` in the state folder (0600), its config
  `$XDG_RUNTIME_DIR/mars-link/together.conf`.

## D-Bus

`org.mars.Link` on the session bus, object `/org/mars/Link`, interface `org.mars.Link1`:
`Devices() -> a(ssss)` (key, name, via: "", "network" or "cable", last address),
`StartPairing() -> s` (the pairing code text), `PairingClosesAt() -> t` (unix seconds the open
window ends; 0 when none), `AnswerPairing(b) -> b` (false when no request is waiting),
`CancelPairing()`, `Forget(s) -> b`, `Ping(s) -> b`; signals `DevicesChanged`,
`PairingRequest(sss(uuuddaua(iiii)a(siiiis)))` (name, key, model, screen: the request's
description, `pairing_request.rs`: `{"model", "screen": <a mars.display body>}`, the screen
cleaned and turned to logical px as `Pointers` rows are; zeros and "" when it told none or
it doesn't add up), `PairingEnded`, `PairingCodeChanged(s)` (the open pairing's
code now, with new addresses or, during setup, a new window), `Pinged(s)`.

Pointer: `Pointers() -> a(sssuuuddaua(iiii)a(siiiis)ss)`: linked devices that told their
display, as (key, name, route: "cable", "bluetooth" or "" (linked, no input route now), width,
height (the device's logical px as turned now), rotation, width_mm, height_mm (0 when no dpi),
corners (logical px; empty when unknown), cutouts (left, top, right, bottom, logical px),
folds (orientation "vertical"/"horizontal", left, top, right, bottom, state
"flat"/"half_opened"), bluetooth: "off" (the Bluetooth route isn't running: it runs
only with pointer sharing), "unpaired" (running, no bond has claimed
for this device), "paired" (it owns an address but isn't reachable now) or "reachable"), link:
how the link itself runs now, "cable", "wifi_direct" (a network link on the direct group's
10.42.0.x) or "wifi" (any other network).
`PointersChanged` on a new or changed display, on every `DevicesChanged`, when reachability
changes and when the set of paired devices changes (checked on the route's 1 s tick). `PlacePointers(a(siiii))` (key, x, y, width, height in the
compositor's logical layout) replaces every placement; the shell's arrangement module sends it
at start, on each change, and when the service gets a new owner (kept in memory only).
`PairBluetooth(s) -> b` asks the device to bond over Bluetooth now (false when the route is
off). `PointerOn() -> s` (key of the device holding the pointer, "" for the laptop) and the signal
`PointerMoved(s)`; `PointerSharing() -> b`, `SetPointerSharing(b)` (universal/CONTEXT.md).

Displays: `SetDisplay(s device, b on)`, `Displays() -> a(sbss)` (key, able, state, detail) and
the signal `DisplaysChanged`; the meanings are in `../display/CONTEXT.md`.

Sound: `Sound() -> a(ssssss)`, `Together() -> (ass)`, `SetTogether(as sinks, s description)`
(refused with words under `--state`) and the signal `SoundChanged`; the meanings are in
`../audio/CONTEXT.md`.

Files: `SendFiles(s device, as paths) -> t` (absolute paths of regular files; refused with
words when the device isn't linked or a path isn't a file), `CancelTransfer(t) -> b`,
`Transfers() -> a(tsbsttss)` (the running ones) and the signal `TransferChanged((tsbsttss))`:
transfer, device key, sending, state ("sending", "receiving", "done", "canceled", "refused",
"failed"), done and total bytes, detail (at the end: the sentence for "done" when sending, the
saved file or folder when receiving, why otherwise).

Setup: `StartSetup() -> s` (the pairing code the page links to; refused with words: no app, no
Wi-Fi radio, hotspot on), `StopSetup()`, `Setup() -> a{sv}` and the signal `SetupChanged(a{sv})`
(at most every 250 ms, the last state always sent). Keys, all always present: `state` ("off",
"starting", "on"), `closed` (why the last run ended: "", "paired", "timeout", "stopped",
"failed"), `detail` (the helper's words while starting, or why it failed), `ssid`, `password`,
`wifiQr`, `phones` (u, joined now), `sent` / `total` (t, bytes of the latest download and the
app's size), `downloads` (u, finished), `closesAt` (t, unix seconds; 0 when off).

## Tests

`tests/common/mod.rs` is the rig every test shares: the private `dbus-daemon` and daemon (`spawn`, torn
down on drop), the bus proxy, pairing by code, and the device side of the link. Each test file keeps
only its own `start` (the daemon's env and its temp folder name).

`tests/pairing_and_link.rs` runs the real binary on a private `dbus-daemon` and plays the device
with `mars-link-proto` by hand: pairs from the code, sends one beacon, is dialled, pings both
ways. It picks a device key larger than the laptop's so the laptop dials: the device side can't
listen on the beacon port itself, because the daemon on the same machine holds it.

A second test there sends a described pairing message: `PairingClosesAt` is 5 minutes out,
`PairingRequest` carries the model and the screen in logical px, and the device dropping its
connection ends the pairing (`PairingEnded`, AnswerPairing false, no window).

`tests/setup_network.rs`: `Setup()` off, `StartSetup` refused without the app and then without
the radio (`--state` turns radios off), `StartPairing` answering within a second. The page's
server and the network's name, passphrase and QR text have unit tests (`setup/`).

`tests/media_control.rs` does the same for media: a fake MPRIS player on the private bus; list,
status, PlayPause, Seek, volume, a metadata change pushed, the player leaving.

`tests/files.rs` plays the device by hand too and speaks the file packets itself: two
offers of the same names land as "boarding-pass.pdf" and "boarding-pass (2).pdf" ("../escape.txt"
stays inside), a 2^60-byte offer is refused for space, a cancel mid-file leaves no part; then
`SendFiles` of 24 MiB arrives whole (about 350-460 MB/s), and `CancelTransfer` reaches the device.

`tests/files.rs` also has the update: no offer while the version file is missing, for an
equal or newer app, or twice for one version; an older app gets an offer with `app` and the
APK whole, and nothing shows in `Transfers`. Unit tests in `files/app_update.rs`: the version
file, the once-per-version rules, the hash check.

`tests/pointers.rs`: the same device tells its display; `mars.display` is in the capabilities
answer, `Pointers` lists it and follows a rotation with its size in mm and corners, a bad body
is ignored, `Forget` drops it.

`tests/sound.rs`: see `../audio/CONTEXT.md` ("Tests"); the private-PipeWire run is
`#[ignore]`d.

`tests/displays.rs`: a device whose capabilities list `mars.display.start` and that told its
screen is listed by `Displays` as able and off; the display packets are in the capabilities
answer; `SetDisplay` is refused under `--state` (on and off); `Forget` drops the row.
