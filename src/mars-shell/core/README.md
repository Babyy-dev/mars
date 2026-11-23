# mars-core

The shell's system daemon: every piece of system logic as a module, one Unix socket for the
ui, the locker and scripts. The design is `INTERFACE.md`; this is its first night's skeleton
(section 8.4).

```
proto/     mars-core-proto: messages, framing, merge patches, list diffs, a mirror, a client
daemon/    mars-core: the hub, the supervisor, the front door, the modules
ctl/       mars-core-ctl: sub | snap | call | topics
bench/     M1, M2, M6 (bench/run.sh), the Qt decoder for M1, the launcher's hot path,
           idle.py (wake-ups and PSS with every module)
goldens/   make_*.py (today's Python) -> *.jsonl (read by the Rust tests; regenerate after a
           change to the Python); make_symbols.py and make_unicode.py write Python's Unicode
           data the launcher and media use; snap_sysroot.py records this machine's power sysfs
           files as daemon/tests/fixtures/sysroot; record_media_http.py recorded the media
           lookups' answers once (daemon/tests/fixtures/http; media_http.py replays them);
           make_calendar.py also writes the made-up calendars in goldens/calendar/, and with
           --real the user's calendars, anonymized, OUTSIDE the repo (~/.cache/mars/core-goldens/);
           make_spawn.py runs today's launch() with recorders in place of Popen (nothing starts);
           make_emoji_place.py the picker's placement() over made-up Hyprland answers;
           make_inbox_chats.py and make_inbox_thread.py drive the real GTK ChatList and Thread on a
           broadway display of their own (broadway.py), never the session's compositor
sidebyside/  power_probe.py, media_probe.py, net_probe.py, audio_probe.py (today's Python,
           read-only, as JSON) and compare_power.py, compare_media.py, compare_net.py,
           compare_audio.py (--private: a PipeWire of its own, driven through changes),
           compare_clipboard.py, compare_calendar.py, compare_vpn.py, compare_inbox.py (a core
           against them, 7.3); compare_inbox_read.py (the inbox's lists and conversations against
           the real Python classes, on the Demo daemon on a private bus; --real: your accounts,
           read only, nothing printed but counts);
           fake_mpris.py, a player for compare_media.py --fake on a private bus
```

Modules: `core` (core.ping, ui.shown, ui.pref.set, prompts), `theme`, `hypr` (read-only; with
`hypr.bar/CONNECTOR`, the bar's workspace slots), `claude` (read-only), `notify` (the notification
server: in dev and test on `org.mars.DevNotifications`, never the live name), `launcher` (the
typing hot path: `launcher.query` -> `launcher.results`; the Things from the other modules' topics,
live while shown; `launcher.activate` for Things and a project's Shift+Enter, through the owning
modules' commands; `launcher.things`),
`media` (read-only: the MPRIS players, the one shown and its position, the tabs, the lyrics;
network only through `MARS_CORE_HTTP_REPLAY`), `power` (read-only: the battery, mode, limit,
switches, details and CPU line; sysfs under
`MARS_SYSROOT`, its state files from `MARS_POWER_STATE_DIR` when set), `record` (the recording
pill; `MARS_RECORD_DIR` for /tmp), `setup` (the setup.sh sheet), `dictate` (the dictation pill's
states and level, its Undo), `wifi` (read-only: iwd's networks, the joined one's link, the
saved ones, the bar, the hotspot's state; never an agent or a scan), `bluetooth` (read-only:
BlueZ's adapter and devices, the bar; never an agent or discovery), `audio` (read-only: one
PipeWire client of its own over the native protocol, `pw.rs`: the defaults and their levels, the
outputs, inputs and apps playing, the bar; `PIPEWIRE_RUNTIME_DIR`/`PIPEWIRE_REMOTE` as for any
client; `settings`: whether Sound Settings… (pavucontrol) is on PATH), `display` (read-only: the backlight, the keyboard's, the night light's flag; sysfs under
`MARS_SYSROOT`), `osd` (the pop-ups as `osd.show` events: `show` and `level` work, from the front
door too; volume, mic, brightness and player don't act yet), `emoji` (the picker's data, search,
sections and the Kitchen's list while it shows; the composer's `emoji.suggest`; `emoji.place`, where the
picker opens, from read-only Hyprland queries; a `mix` flag per emoji; a base's stickers `emoji.mixes/GLYPH`,
`emoji.sticker` downloading one, which acts), `clipboard`
(read-only: `cliphist list` while the picker shows, thumbnails in the cache), `calendar`
(read-only: the calendars' events from their cached files, expanded in Rust, the agenda as
`calendar.events/FROM/TO`; no downloads), `vpn` (read-only: the tunnel's state, the bar's shield,
the panel's pages, from the same files mars-vpn reads; /sys, /var/lib and /run under
`MARS_SYSROOT`; no wg, ip, nft, systemctl or pkexec), `inbox` (the bridge's read side: the inbox daemons' states and unread counts, the bar's icon, the call
there is; the launcher's recent chats, the peek's and the window's chat lists, conversations, WhatsApp
Status, a passthrough for reads; only the daemons' reads are ever called, and Media only by a core
that may act: bridge.rs's gate), `gesture` (three-finger swipes from the touchpad through libinput, replaying Hyprland's
rules, for the bar's pill), `session` (read-only: locked from Hyprland's lock notifier or a locker
of core's, sleep and resume from logind's signal), `spawn` (starting programs for the ui as today's
launch() does: `spawn.cmd`, `spawn.open`, `spawn.app`; an app in a systemd scope of its own that core
makes itself (no uwsm-app), setsid; it acts, so a dev core
refuses it unless `--allow spawn`), and in the test profile `test`/`test2`.

A dev or test core keeps its own XDG_STATE_HOME and XDG_CACHE_HOME (options.rs); the readers
that must see the user's real ones (cliphist's history, the calendars' cache) get them through
`options::user_dir`.

Topics with arguments (`hypr.bar/eDP-1`, `inbox.thread/WhatsApp/...`) exist while someone
follows them; `topics` lists their families as `hypr.bar/*`. A `snap` with `"ready": false` is a
placeholder: the topic's module hasn't published it yet (or is restarting).

## Build and test

The build tree lives outside the repo, in `~/.cache/mars/core-target`:

```sh
cd src/mars-shell/core
make                     # cargo build --release --locked, into ~/.cache/mars/core-target
make test                # cargo test --profile quick
# or by hand:
export CARGO_TARGET_DIR=$HOME/.cache/mars/core-target
cargo build --release && cargo test --profile quick
```

`release` is what gets installed: thin LTO, and incremental, so a one-file edit rebuilds in
about a quarter of the time. `quick` is release without LTO, for tests and lints: a one-file
edit rebuilds in seconds, and nobody runs those binaries for speed.

The tests start their own cores (`--profile test`, each in a temp directory, killed with the
test) and touch nothing of the session; the notify tests run their own `dbus-daemon` with a
minimal config; `tests/spawn.rs`'s cores have a PATH of fake programs only, so no real app is
ever started. A test core that starts apps (spawn, handlers, launcher, calendar, gamemode) gets a
private session bus with `tests/common/user_manager.rs`'s fake systemd manager: on the real bus it
would make real scopes, and with `/usr/bin` on its PATH start real programs on the desktop. Regenerate the goldens after a change to the Python:
`python3 -I goldens/make_claude.py` (and the other `make_*.py`).
Side by side for the read-only modules of round seven (each starts its own test-profile core,
so a dev core someone else runs is never touched; nothing is printed of the user's contents):
`python3 -I sidebyside/compare_audio.py [SECONDS] [EVERY]` (this machine's PipeWire) and
`--private` (a PipeWire of its own: channel volumes, mutes, defaults, streams),
`python3 -I sidebyside/compare_clipboard.py`, `python3 -I sidebyside/compare_calendar.py`,
`python3 -I sidebyside/compare_vpn.py [SECONDS] [EVERY]` (also against the live daemon's bar file),
`python3 -I sidebyside/compare_inbox.py [SECONDS] [EVERY]` (the session bus, read-only),
`python3 -I sidebyside/compare_launcher.py [ROUNDS]` (the launcher's Things against settings.py on
this machine, read only; prints counts and field names only),
`python3 -I sidebyside/compare_inbox_read.py [ROUNDS]` (the Demo on a private bus; `--self-test`;
`--real [SAMPLES]`: your accounts, read only).
Measurements: `bench/run.sh` (M1, M2, M6); the launcher's hot path: `python3 -I bench/launcher.py
SEQ.json` (writes the keystroke sequences, times the Python), then `launcher SOCKET SEQ.json`
(from the target dir) against a dev core. Idle cost: `python3 -I bench/idle.py` (starts and stops
its own dev core). Power side by side with the live Python: `python3 -I sidebyside/compare_power.py
120 5` (starts and stops its own dev core; read-only).

## Run a dev core beside the live shell

```sh
T=$HOME/.cache/mars/core-target/release
$T/mars-core --profile dev &                     # everything in $XDG_RUNTIME_DIR/mars-dev/
$T/mars-core-ctl --dev topics                    # the catalog
$T/mars-core-ctl --dev snap theme
$T/mars-core-ctl --dev sub hypr.workspaces       # snapshot, then list ops as they come
$T/mars-core-ctl --dev sub --values claude.sessions   # the whole list after each change
$T/mars-core-ctl --dev call core.ping
kill $(cat $XDG_RUNTIME_DIR/mars-dev/core.pid)   # stop it (never pkill)
```

The dev core claims nothing: no bus names, no front door at the live path, no writes to the
live shell's files, only `j/` queries and the event stream of Hyprland, read-only on
`~/.claude`. It is in observe mode: commands that would change the system answer
`err denied` (`--allow MOD,...` lifts that per module, with the user there). Times and the
Claude step refresh only while a ui says `claude` is shown (`ui.shown`), as the design asks.

Notifications to the dev core's server (it never touches the live shell's):

```sh
$T/mars-core-ctl --dev sub --values notify.toasts &
gdbus call --session --dest org.mars.DevNotifications --object-path /org/freedesktop/Notifications \
  --method org.freedesktop.Notifications.Notify Test 0 '' 'Hello' 'Your code is 123456' '[]' '{}' 3000
```

Logs go to stderr: `MARS_CORE_LOG=debug` shows every command (secrets redacted);
`MARS_CORE_LOG=mars_core::cmd=debug` only those.

## From the shell with nc

The protocol is one JSON object per line, so `nc -U` and typing is a test:

```
$ nc -U $XDG_RUNTIME_DIR/mars-dev/core.sock
{"t":"hello","proto":1,"role":"ctl"}
{"t":"sub","id":"s1","topics":["theme","hypr.workspaces"]}
{"t":"cmd","id":"1","do":"core.ping"}
```

Core answers `welcome` (with the catalog), a `snap` per topic, `ok` for `s1`, then `ok` for
`1`, and from then on `set` / `list` lines as things change (switch a workspace). Ctrl-C ends it.

The front door (the old datagram words) of the dev core is `$XDG_RUNTIME_DIR/mars-dev/front.sock`;
`mars-core-ctl --dev sub core.front` shows where each datagram went:

```sh
python3 -c 'import os, socket, sys; socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM).sendto("\0".join(sys.argv[1:]).encode(), os.environ["XDG_RUNTIME_DIR"] + "/mars-dev/front.sock")' toggle claude
```

## Profiles

| | sockets, pidfile | modules | acts |
|---|---|---|---|
| `live` (default) | `$XDG_RUNTIME_DIR/mars/core.sock`, front door `$XDG_RUNTIME_DIR/mars-shell.sock`, `mars-core.pid` | all | yes; refuses to start while the Python shell owns the front door |
| `dev` | `$XDG_RUNTIME_DIR/mars-dev/{core,front}.sock`, `core.pid` | all | observe mode |
| `test` | `--dir PATH` | `test,test2` (or `--modules`) | yes (`--observe` to try observe mode) |

`MARS_CORE_PROFILE` sets the profile; `MARS_CORE_DIR` moves the live socket. Modules read
`XDG_CONFIG_HOME` (theme), `HYPRLAND_INSTANCE_SIGNATURE` (hypr), `CLAUDE_CONFIG_DIR` (claude) as
today's Python does. Under systemd: `Type=notify` (READY, WATCHDOG at half of `WatchdogSec`) and
socket activation with fd names `core` and `front` work (section 5.6); no unit files yet.
