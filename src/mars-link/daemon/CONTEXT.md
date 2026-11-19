# mars-link (the laptop daemon)

Keeps an encrypted link to each paired phone or tablet that is reachable, using
`mars-link-proto` (see `../proto/CONTEXT.md` for the wire formats and handshakes). One process
per session, single instance through its D-Bus name.

## Shape

- `hub/` owns all state (pairs, links, the pairing window, the beacon schedule) in one task.
  Everything else is a small task that reports to it over one channel (`HubEvent`): the TCP
  listener, each dial, each link, each beacon socket, the network watch, the D-Bus methods.
  Handshake crypto runs inside the hub (a few Curve25519 operations); socket waits never do.
- `link_task.rs` carries one link: a reader and a writer around the session's opener and sealer.
  A link is replaced, never merged: a new handshake with the same device drops the old link.
- State lives in `$XDG_STATE_HOME/mars-link` (default `~/.local/state/mars-link`), mode 0700:
  `identity` (the 32-byte private key) and `pairs.json` (each device's key, name, pair secret,
  last accepted handshake time, last address). `--state DIR` points it elsewhere (tests).

## Finding devices

- Networks: every up, non-loopback interface with a private IPv4 address. The broadcast address
  is computed from the netmask: the hotspot's `ap0` reports its own address as broadcast.
  rtnetlink's IPv4 address group wakes a re-read.
- Joining a network restarts announcing: a beacon per unlinked pair to each network's broadcast
  address and the pair's last address, at that pair's beacon port, every 2 s doubling to 5 min,
  stopping once every pair is linked. A lost link restarts it too.
- Receiving: one UDP socket per beacon port in use (each pair's ports for yesterday, today and
  tomorrow, so a midnight or a clock a little off never misses), redone at each UTC midnight.
- On a valid beacon the side with the smaller public key dials the address it came from at the
  port inside it; the other side answers an announce with a unicast answer beacon and waits.
  A beacon from a device that is already linked still leads to a dial: it means the device lost
  the link, and the new handshake replaces the stale one.
- The dialer redials every hour (rekey); a failed redial is retried a minute later.
- Everything listens inside `LINK_PORTS`, which `root/apply.sh` opens in ufw to private
  addresses only.

## Pairing

`StartPairing` opens a TCP listener for 5 minutes and returns the pairing code text (the QR
code's content): the laptop's key, a one-time secret, and every local address with that port.
The first message sealed with the secret raises `PairingRequest(name, key)`; strangers and wrong
secrets are dropped silently and the window stays open. `AnswerPairing(true)` stores the pair
(name, secret, and the address it came from, where the first beacons go) and starts announcing.
The laptop's name sent to the device is its hostname.

## D-Bus

`org.mars.Link` on the session bus, object `/org/mars/Link`, interface `org.mars.Link1`:
`Devices() -> a(ssbs)` (key, name, linked, last address), `StartPairing() -> s`,
`AnswerPairing(b) -> b` (false when no request is waiting), `CancelPairing()`, `Forget(s) -> b`,
`Ping(s) -> b`; signals `DevicesChanged`, `PairingRequest(ss)`, `PairingEnded`, `Pinged(s)`.

## Packets

Link messages are KDE Connect style JSON packets (`{"id", "type", "body"}`), one per link
message (no newline framing). Only `kdeconnect.ping` is handled so far.

## Tests

`tests/pairing_and_link.rs` runs the real binary on a private `dbus-daemon` and plays the device
with `mars-link-proto`: pairs from the code, sends one beacon, is dialled, pings both ways. It
picks a device key larger than the laptop's so the laptop dials: the device side can't listen
on the beacon port itself, because the daemon on the same machine holds it.
