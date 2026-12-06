# wifi

`wifi` (INTERFACE 3.6) reads iwd's objects from its object manager on the system bus
(`util/objmgr.rs`), as the bar's Network source and the Wi-Fi panel show them, and the
hotspot's state as its root helper writes it. `view.rs` holds the formatters, the panel's
rows and lists, the details and saved pages, the hotspot summary and the bar's Network source.
Golden-tested by `goldens/wifi.jsonl` (made-up iwd objects).

## What it calls (strictly a reader of iwd)

- GetManagedObjects, with NO_AUTO_START: asking never starts iwd.
- While the panel shows: `Station.GetOrderedNetworks` (signal levels, in 100ths of a dBm) when
  the panel first sees a station and after each scan iwd does by itself, and
  `StationDiagnostic.GetDiagnostics` (the joined network's numbers) every 6 s, every 2 s while
  `wifi.details` shows. An empty diagnostics answer counts as none.
- The joined network's addresses come from `ip -j addr`, `ip -j route` and
  `resolvectl dns IFNAME`, once per connection.
- The hotspot: `/run/mars-hotspot/state.json` (`MARS_HOTSPOT_STATE` in tests) through inotify on
  its folder, missing reads as `{"state": "off"}`. The folder is made at boot
  (`root/etc/tmpfiles.d/mars-hotspot.conf`) and the helper empties it, never removes it, so the
  watch is normally taken once. One that can't be taken (the folder isn't there yet: a first
  deploy before apply.sh ran tmpfiles) or that ends (IN_IGNORED) is taken again every 30 s
  (`REWATCH`) while it is missing, rather than a watch on `/run` itself, whose churn would wake
  the module all day. A run
  that ended itself leaves `"failed"` with the reason in `detail` and when in `since` (the
  helper's docstring). `HotspotState` is the one typed read of the file: the state as shown,
  the reason of a run that gave up (shown as `"off"`), and who holds the card. The folder is the
  machine's, not a user's: a state whose `user` names someone else (the helper writes the name
  core knows as `$USER`) is another user's run, read as `"off"` with no reason, since that run
  owns the folder and a refused run of this user leaves nothing there. The name from
  `~/.config/mars/hotspot.json` (never its password); `iw dev ap0 station dump` for who is on
  it, while it's on and the panel shows.

## iwd facts

- Bitrates come in units of 100 kbit/s.
- `LastConnectedTime` is ISO 8601 with a `Z`; `wifi.saved` publishes it as `joined_at` (ms) and
  the guest passes publish `joined_at` from the hotspot's `at`; the ui words them with
  `Format.joined`.
- The panel's list keeps its order until the set of networks, or the set that has a signal
  level, changes; then it sorts again strongest first.

## Acting (actions.rs, agent.rs)

Only a core that may act (`--allow wifi`, or not observing) exports the password agent at
`/com/marslinux/shell/wifi_agent`, registers it each time iwd appears (`AlreadyExists` is fine),
and scans as the panel opens. iwd asks the agent of whoever called Connect, so a dev core's joins
ask core while the live shell's ask the live shell.

- `wifi.join` answers when Connect does (up to 180 s, typing included), so it has no mailbox
  timer. A wrong password (Failed, Aborted or Timeout after one was given) joins again with the
  note "That password didn't work. Try again.", under the same reply. Aborted, Canceled,
  InProgress and Busy without a password given end quietly. Other failures put iwd's reason on
  the row for 8 s; the reply is `{joined, error?}`, never `failed`, because the ui shows `failed`
  replies on the panel's line and join failures show only on the row.
- A passphrase is asked for (`wifi.passphrase` prompt) only while the panel shows and no other
  network is joining; otherwise iwd gets `Canceled "not now"`. The panel closing, the ui going,
  another join, or iwd's Cancel take the prompt away.
- Switch, disconnect, forget and Auto-Join failures answer `failed` and also stand as `error` in
  the state for 8 s. The messages are iwd's own text, without GDBus's `GDBus.Error:NAME:` prefix.

`wifi.join_hidden {name, password}`: Station.ConnectHiddenNetwork; the password goes to iwd's agent
call (no password: Canceled and "That network needs a password."); failures answer `failed` with
its own texts. `wifi.wps {on}`: SimpleConfiguration PushButton (130 s) answers once done
(`aborted` when stopped, no error shown) or Cancel for `on: false`. `wifi.signin` opens
http://neverssl.com through `spawn.open` (needs `--allow spawn`).

## The bar's signal bars (signal.rs)

A core that may act serves iwd's SignalLevelAgent at `/com/marslinux/shell/bar_signal` and
registers it with the joined station (floors -60, -67, -74, -81 dBm; `AlreadyExists` is fine),
again after iwd restarts or releases it. iwd calls `Changed(station, level)` only when the
signal crosses a floor; level 0 is the strongest band, so bars are 4 minus the level. Nothing
polls: until iwd first says, and in a dev core, a joined network shows 4 bars.

## A cable in the bar (uplink.rs)

The bar's Network source shows a cable when a cable carries the traffic: the link holding the
cheapest default route in the main table (networkd's metrics: 100 for a cable, 600 for Wi-Fi;
wg-quick's default sits in its own table, so a VPN keeps showing what is under it). A cable to
a machine with no gateway has no default route, so Wi-Fi stays the one shown. A cable is a
link of `Type` `ether` with no `Kind` (bridges, veth and other virtual links have one).
networkd decides addresses and routes, so it is what is asked: `Manager.Describe`
(NO_AUTO_START, so a machine without networkd never starts it), again on every
`PropertiesChanged` under `/org/freedesktop/network1` (what is already queued is one ask).
Only `glyph` and `tooltip` of `wifi.bar` change; `kind`, `name` and `bars` stay Wi-Fi's own,
because `vpn` and the launcher read them as Wi-Fi's state. The hotspot's glyph still comes first.

zbus can't check a well-known sender on its side, so networkd's signals reach every match rule
on the same connection. `objmgr::mirror` keeps only what iwd's current owner sent.

## The doorbell (doorbell.rs)

While approval is on, a device that joins with the main password waits in state.json's
`pending` (the root helper's nft set). A core that may act rings for each one with a
notification on the session bus (`org.freedesktop.Notifications`, so core's own notify module
when it serves the name) with Allow and Block, keyed `mars-hotspot-MAC` so a name that DHCP
gives later replaces the same card. Allow or Block edits hotspot.json as the panel's buttons do;
a card closed by hand isn't rung again while that device waits; a device that stops waiting
has its card closed. The raw `pending` list is used (the panel's list hides those already decided).

## The captive-portal check (portal.rs)

While the panel shows and a network is joined, `link()` asks `http://nmcheck.gnome.org/
check_network_status.txt` through `mars_fetch::http::Http` (curl, redirects followed; the same
`MARS_CORE_HTTP_REPLAY` replay applies), once per joined network and again after 300 s. The
answer comes back through a channel, so a slow one never holds the loop; 5 s and it counts as
unknown. A body that isn't `NetworkManager is online` (first 200 bytes, trimmed) is a portal:
the state `wifi` gets `portal: true` (the ui shows "Sign-in required" and the sign-in row).
Any other result (offline, non-200) clears it. Leaving the joined state or
`wifi.signin` forgets the result, so the next link tick asks again. A dev core with no
recording answers "offline", so it never shows a portal.

## The hotspot (hotspot.rs)

The hub routes `hotspot.*` here. Topic `hotspot` is the page as the panel shows it, with
the password (5.4). `hotspot.power` runs `systemctl start|stop --no-block
mars-hotspot@USER.service` (the polkit rule allows it for the user at the seat) and answers once
state.json agrees, or after 8 s: `failed` "Couldn't start" for a start, `{}` for a stop;
meanwhile `running` and the subtitle follow the ask. A `"failed"` state is fresh when written
since the last start core asked for, or since core started following (whoever started that run:
core, mars-link, a terminal); an older one is an earlier run's. A fresh one's reason is the
topic's `error` until the next run writes its own state, and a start ask answers `failed` with it
("No Wi-Fi adapter") as soon as it shows. While another user's run holds the card, a start
answers `failed` "In use by NAME's hotspot" at once: the helper turns it away (exit 3) without
writing anything this user could read. Settings edits re-read
`~/.config/mars/hotspot.json` first (the doorbell writes it too), made with the machine's
name and a new password on first use, written 0600 through a temp file; the root side picks
them up. Devices come from `iw dev ap0 station dump` with `/run/mars-hotspot/leases` and
`/var/lib/mars-hotspot/USER.json`, polled with the link numbers while the panel shows.
`hotspot.qr` (`qrencode -t ASCII -m 0 -l M`, one character per module) and
`hotspot.random_password` change nothing, so they answer in observe mode too.
