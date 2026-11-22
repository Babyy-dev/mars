# wifi

`wifi` (INTERFACE 3.6) reads iwd's objects from its object manager on the system bus
(`util/objmgr.rs`), as the bar's Network source and the Wi-Fi panel show them, and the
hotspot's state as its root helper writes it. `view.rs` is ported from `panels/wifi/iwd.py`
(the formatters), `panel.py` (`read`, `draw_main`, `draw_list`, `network_row`), `pages.py`
(`draw_details`, `draw_saved`), `hotspot_page.py` (`hotspot_summary`) and the bar's Network
source. Golden-tested by `goldens/make_net.py` → `goldens/wifi.jsonl` (the panel's and the
bar's own code over made-up iwd objects).

## What it calls (strictly a reader of iwd)

- GetManagedObjects, with NO_AUTO_START: asking never starts iwd.
- While the panel shows: `Station.GetOrderedNetworks` (signal levels, in 100ths of a dBm) when
  the panel first sees a station and after each scan iwd does by itself, and
  `StationDiagnostic.GetDiagnostics` (the joined network's numbers) every 6 s, every 2 s while
  `wifi.details` shows. An empty diagnostics answer counts as none (it is falsy in Python).
- The joined network's addresses come from `ip -j addr`, `ip -j route` and
  `resolvectl dns IFNAME`, once per connection (iwd.py's `addresses()`).
- The hotspot: `/run/mars-hotspot/state.json` (`MARS_HOTSPOT_STATE` in tests) through inotify,
  missing reads as `{"state": "off"}` (hotspot.py's `state()`); the name from
  `~/.config/mars/hotspot.json` (never its password); `iw dev ap0 station dump` for who is on
  it, while it's on and the panel shows.

## iwd facts

- Bitrates come in units of 100 kbit/s.
- `LastConnectedTime` is ISO 8601 with a `Z`; `wifi.saved` publishes it as `joined_at` (ms) and
  the guest passes publish `joined_at` from the hotspot's `at`; the ui words them with
  `Format.joined`.
- The panel's list keeps its order until the set of networks, or the set that has a signal
  level, changes; then it sorts again strongest first (draw_list).

## Acting (actions.rs, agent.rs; wifi/actions.py)

Only a core that may act (`--allow wifi`, or not observing) exports the password agent at
`/dev/marsian/shell/wifi_agent`, registers it each time iwd appears (`AlreadyExists` is fine),
and scans as the panel opens. iwd asks the agent of whoever called Connect, so a dev core's joins
ask core while the live shell's ask the live shell.

- `wifi.join` answers when Connect does (up to 180 s, typing included), so it has no mailbox
  timer. A wrong password (Failed, Aborted or Timeout after one was given) joins again with the
  note "That password didn't work. Try again.", under the same reply. Aborted, Canceled,
  InProgress and Busy without a password given end quietly. Other failures put Python's words on
  the row for 8 s; the reply is `{joined, error?}`, never `failed`, because the ui shows `failed`
  replies on the panel's line and the Python showed join failures only on the row.
- A passphrase is asked for (`wifi.passphrase` prompt) only while the panel shows and no other
  network is joining; otherwise iwd gets `Canceled "not now"`. The panel closing, the ui going,
  another join, or iwd's Cancel take the prompt away.
- Switch, disconnect, forget and Auto-Join failures answer `failed` and also stand as `error` in
  the state for 8 s. The messages are iwd's own text, without GDBus's `GDBus.Error:NAME:` prefix
  the Python showed.

`wifi.join_hidden {name, password}`: Station.ConnectHiddenNetwork; the password goes to iwd's agent
call (no password: Canceled and "That network needs a password."); failures answer `failed` with
actions.py's texts. `wifi.wps {on}`: SimpleConfiguration PushButton (130 s) answers once done
(`aborted` when stopped, no error shown) or Cancel for `on: false`. `wifi.signin` opens
http://neverssl.com through `spawn.open` (needs `--allow spawn`).

## The bar's signal bars (signal.rs; bar/sources.py's Network)

A core that may act serves iwd's SignalLevelAgent at `/dev/marsian/shell/bar_signal` and
registers it with the joined station (floors -60, -67, -74, -81 dBm; `AlreadyExists` is fine),
again after iwd restarts or releases it. iwd calls `Changed(station, level)` only when the
signal crosses a floor; level 0 is the strongest band, so bars are 4 minus the level. Nothing
polls: until iwd first says, and in a dev core, a joined network shows 4 bars, the Python's
default.

## The doorbell (doorbell.rs; panels/wifi/doorbell.py)

While approval is on, a device that joins with the main password waits in state.json's
`pending` (the root helper's nft set). A core that may act rings for each one with a
notification on the session bus (`org.freedesktop.Notifications`, so core's own notify module
when it serves the name) with Allow and Block, keyed `mars-hotspot-MAC` so a name that DHCP
gives later replaces the same card. Allow or Block edits hotspot.json as the panel's buttons do;
a card closed by hand isn't rung again while that device waits; a device that stops waiting
has its card closed. The raw `pending` list is used, as the Python did (the panel's list hides
those already decided).

## The captive-portal check (portal.rs; iwd.py's `captive()`, panel.py's `look_up`)

While the panel shows and a network is joined, `link()` asks `http://nmcheck.gnome.org/
check_network_status.txt` through `util::http::Http` (curl, redirects followed; the same
`MARS_CORE_HTTP_REPLAY` replay applies), once per joined network and again after 300 s. The
answer comes back through a channel, so a slow one never holds the loop; 5 s and it counts as
unknown. A body that isn't `NetworkManager is online` (first 200 bytes, trimmed) is a portal:
the state `wifi` gets `portal: true` (the ui shows "Sign-in required" and the sign-in row).
Any other result (offline, non-200) clears it, as Python's `None`. Leaving the joined state or
`wifi.signin` forgets the result, so the next link tick asks again. A dev core with no
recording answers "offline", so it never shows a portal.

## The hotspot (hotspot.rs; hotspot.py, hotspot_page.py)

The hub routes `hotspot.*` here. Topic `hotspot` is the page as draw_hotspot shows it, with
the password (5.4). `hotspot.power` runs `systemctl start|stop --no-block
mars-hotspot@USER.service` (the polkit rule allows it for wheel) and answers once
state.json agrees, or after 8 s: `failed` "Couldn't start" for a start, `{}` for a stop;
meanwhile `running` and the subtitle follow the ask, as hs_asked did. Settings edits re-read
`~/.config/mars/hotspot.json` first (the doorbell writes it too), made with the machine's
name and a new password on first use, written 0600 through a temp file; the root side picks
them up. Devices come from `iw dev ap0 station dump` with `/run/mars-hotspot/leases` and
`/var/lib/mars-hotspot/USER.json`, polled with the link numbers while the panel shows.
`hotspot.qr` (`qrencode -t ASCII -m 0 -l M`, one character per module) and
`hotspot.random_password` change nothing, so they answer in observe mode too.
