# vpn

`vpn` (INTERFACE 3.15) is today's mars-vpn: what the VPN is doing and how the bar and the
panel show it, the panel's and the CLI's verbs, and the background half that was
mars-vpn-daemon (now run only with the legacy shell). The read side is ported from
`panels/vpn` (`tunnel.status()`, `places.profiles()` / `locations()` / `resolve()` /
`key_title()` / `describe()` / `target()`, `bar.bar_json()`, and the panel's `refresh()` as
the panel opens). `model.rs` is pure: `Files` is everything read at
one moment, `now` the clock. Golden-tested by `goldens/make_vpn.py` → `goldens/vpn.jsonl`.

## What it reads

- `/sys/class/net/*` in directory order: an interface is WireGuard when its `uevent` says
  `DEVTYPE=wireguard`. The tunnel is the first WireGuard interface the index names. Its
  received packets are `statistics/rx_packets`, counted only when all four of rx/tx bytes and
  packets read (the Python reads them as one tuple).
- `/var/lib/mars-vpn/profiles.json`: the root helper's index (`[]` when missing or unreadable).
- `~/.local/state/mars/vpn.json` (`load_state()`, `{}` when missing or unreadable) and
  `vpn-places.json` (Mullvad hostname → `[cc, country, city]`). A dev core reads the real ones
  too: read, never written.
- `/run/mars-vpn/killswitch`: the kill switch's owner, stripped (none when missing or empty).
- `/etc/mars/vpn-helper`: present means the helper is set up; missing gives NO_HELPER.
- All system paths sit under `MARS_SYSROOT` (default `/`); tests point it at a made-up tree.

Reading runs no wg, ip, nft, systemctl, journalctl, pkexec or network; only the acting verbs
and the keeper run programs (below).

## What wakes it (nothing polls at rest)

- A `SUBSYSTEM=net` uevent: an interface came or went (wg-quick up or down).
- inotify on the state dir (vpn.json, vpn-places.json: the live daemon's and the panel's
  writes), on `/var/lib/mars-vpn`, on `/run` (for `mars-vpn` coming or going) and on
  `/run/mars-vpn`. Directories that don't exist yet are tried again every 30 s.
- A tunnel that is up but hasn't received anything: its counters every 3 s (the daemon's
  TICK_VERIFY), and the 12 s edge (VERIFY_FOR after `up_since`) where "connecting" becomes
  "silent".
- While the panel shows: every second, for the hero's "Connected · 5:02" clock.

## Topics and commands

- `vpn`: kind, name, cli (`mars-vpn status`'s line), bar {glyph, class, alt, tooltip}, the
  panel's main page, exit, trusted, ssid (the name `wifi.bar` shows when connected),
  helper_missing; busy (the place being connected to, "" while disconnecting), killswitch_busy
  and error (8 s) from the acting verbs.
- `vpn.places` and `vpn.servers` (the panel's sub-pages' rows) are filled only while `vpn` or
  `launcher` is shown; the ui filters places by its search and folds cities.
- `vpn.status` answers {kind, text}. Acting verbs: see below; `denied` in observe mode.

## Acting (act.rs, tunnel.rs, state_file.rs; tunnel.py, files.py, the panel's handlers)

The same units and files as the panel: `systemctl --no-ask-password start|stop
wg-quick@NAME` and `reload-or-restart|stop mars-vpn-killswitch@NAME` (the polkit rule lets
wheel do these without a password), `journalctl` for wg-quick's last words, `ping` for the
fastest of a place's servers (6 at most, in parallel), vpn.json written as save_state does
(indent 1, an unreadable file moved aside to `vpn.json.unreadable-SECONDS`). A finished verb
asks the keeper to look again at once (the Python's SIGUSR1 to its daemon). up/down/toggle/pick hold `busy` (one at a
time; another answers `busy`), killswitch `killswitch_busy`; a failure answers `failed` with
the Python's words and stands as `error` in `vpn` for 8 s. A refused kill switch is disarmed
again (the panel's killswitch_done). `up {place}` is the CLI's: a name without "/" is one
server, else a place key; `pick` stays put when already on one of the place's servers.
`remove` runs `pkexec /etc/mars/vpn-helper remove NAMES` (asks for the password: core's
polkit agent), "Cancelled" on 126/127, other failures also as a notification.

`import {paths?}` (import.rs, importing.rs; files.py and the panel's pick_files): without
`paths` (the panel's "Add Servers…") core opens the portal's FileChooser itself (several
files, the "WireGuard configs (.conf, .zip)" filter, starting in the XDG Downloads folder),
and says what went wrong in a notification, as the panel's after_password did; with `paths`
(mars-vpn import) it doesn't. Zips are opened with `bsdtar` (libarchive, which pacman needs,
so it is always there), only their `*.conf` entries, each config at most 64 KiB, into
`$XDG_RUNTIME_DIR/mars-vpn/import-PID` (tmpfs, 0700: the keys never touch the disk), removed
after. Names follow profile_name(); one `pkexec vpn-helper import NAME PATH...` for all of
them. Mullvad names fetch Mullvad's relay list into vpn-places.json. The reply is
`{added, message, skipped}`; `skipped` is the Python's "Skipped N that weren't WireGuard
configs", which the CLI prints as its error.

## The keeper (keeper.rs, keeping.rs; daemon.py)

`Keeper` is daemon.py's Daemon as a state machine over `Network` (keeper_tests.rs runs it on a
fake): auto-connect on Wi-Fi that isn't trusted (and off again when an automatic one meets a
trusted network), a tunnel that drops, goes silent past 45 s, stops answering for 75 s or has
traffic going around it brought back with the Python's waits (10 s doubling to 5 min) and
words, a tunnel brought up outside adopted, a removed server forgotten. Only a core that may
act for vpn keeps it: a dev core logs that it doesn't.

- Jobs run one at a time on the blocking pool (they run systemctl, ip, journalctl); wakes
  that come meanwhile wait for it to come back.
- A job and an acting verb (all but `remove`, which waits on a password) never run at once:
  both take `OneChange`'s turn. Otherwise the keeper's start or reconnect reads `profile`
  saved by `up` before wg-quick has the interface, and starts the unit a second time.
- Wakes: rtnetlink's link and IPv4/IPv6 rule groups (`ip monitor link rule`, which the Python
  ran as a child), `wifi.bar` changing (the Python followed iwd with `gdbus monitor`; the
  network is `wifi.bar`'s name while its kind is `connected`, which includes iwd's roaming),
  a verb finishing, an exit lookup done, and its own timers.
- The network known at start is `wifi.bar` at that moment; when the wifi module hasn't
  published yet, the first one seen counts as arriving on it (the Python's case when its
  daemon started before iwd connected).
- The exit (where the internet sees you) is looked up with curl as network.py did, at start,
  on a new network and whenever the tunnel changes, and saved in vpn.json under `exit` with
  `seen` for servers Mullvad's list doesn't name. A test core looks up nothing unless
  `MARS_CORE_VPN_EXIT_URLS` (comma-separated) says where.
- Notifications use the key "mars-vpn" (the Python's synchronous hint), critical where the
  Python's were.
- The bar's `$XDG_RUNTIME_DIR/mars-vpn/bar.json` isn't written: only the legacy bar read it.

## The exit (where the internet sees you)

It is the one the live daemon last looked up and saved in vpn.json under `exit`, for this
tunnel (`for`; null means your own connection). The panel would look again after 600 s
(EXIT_FRESH); core doesn't fetch, so it shows the saved one at any age and marks `fresh`.
The goldens use the panel's rule (fresh only), as the panel opening shows it.

## Python corners kept

- `key_title()` of a key without a "/" raises in Python; here it is None.
- The hero clock is `int()` then floor division, so a start in the future shows "-1:55".
- The own-server count runs over every index entry, valid names or not.
- `locations()` keeps insertion order, as the Python's dicts do: provider > country > city;
  own servers and servers without a country are listed one by one.
- Python truthiness is copied for JSON values (`truthy`, also used by other modules).

## Python corners not kept

Shapes the Python raises on read as empty here: a state file holding a list, an index entry
that isn't an object, a name that isn't a string.
