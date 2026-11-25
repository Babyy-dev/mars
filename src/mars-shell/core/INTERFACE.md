# mars-core: the interface between core, ui and locker

Designed 2026-11-14; brought in line with what was built on 2026-11-15 (port step P2b): every
change is marked **As built** (or "was …" inline) and listed in "Changes after building" below.
Inputs: the per-feature behaviour notes written for the port, `src/mars-inbox`, the Python
daemons and root helpers. Where a decision hinged on a detail, the Python source or the system
was read, and it is said below.

Checked against source or system tonight:
- The visualiser is `cava` with **5 bands at 20 fps** (`panels/media/wave.py:20-43`), not a 120 Hz
  spectrum. The lock screen redraws at 60 fps only while it springs (`lock.py:45-46`).
- The Wi-Fi agent refuses a passphrase ask unless the panel is shown (`wifi/actions.py:79-81`);
  the Bluetooth agent refuses when the panel is hidden (`bluetooth/actions.py:192-194`).
- polkit is 128: `polkit-agent-helper-1` is **not setuid**; it is socket-activated
  (`/run/polkit/agent-helper.socket`, `polkit-agent-helper@.service`). A Rust agent must either
  use `libpolkit-agent-1` or speak that socket.
- Installed: hyprland 0.57.2, pipewire 1.6.11, wireplumber 0.5.19 (`Wp-0.5` typelib), iwd 3.12,
  bluez 5.88, qt6-base 6.12. Tools: `nc` (OpenBSD, has `-U`), `jq`, `dbus-daemon`,
  `varlinkctl`. Not installed: `socat`, `python-dbusmock`.
- `mars-idle-sleep` checks the host is alive through `$XDG_RUNTIME_DIR/mars-core.pid` (or the legacy shell's `mars-shell.pid`).

### Changes after building (2026-11-15, P2b)

Topic names and fields as the modules publish them now (`mars-core-ctl topics`); the decisions
are marked where they are in the text.
- 0.4 / 3.9 / 9.4: audio reads PipeWire's native protocol in pure Rust (no GLib, no C libraries).
- 2.5: one name space for topics and event channels: `session`'s channel is `session.events`.
- 3.2: `hypr.bar/CONNECTOR` (a family: the bar's workspace slots) added.
- 3.3: `gesture.swipe` has no `cancel` (a swipe that goes nowhere ends with `to: null`); libinput
  through dlopen on a thread of its own; no re-read of the workspaces after a swipe.
- 3.6 / 3.7: `wifi.known` is `wifi.saved`; `wifi.bar` and `wifi.hotspot` (the hotspot's read
  side, no password) are topics of `wifi`; `wifi.link` has no page argument.
- 3.8: `bluetooth.bar` added. 3.11: `osd` is the event channel (`osd.show`), `control` keeps the
  Python's "volume"/"brightness" names.
- 3.13: `media.now` grew `bar_tooltip`, `artist`, `album`, `tooltip`, `art_url`, `seekable`;
  `media.players` rows are `{id, identity, title, tab, active, hidden_of}`; Playerctl's order kept.
- 3.15: `vpn` is the panel's main page as the Python composes it plus `bar {glyph, class, alt,
  tooltip}`; `vpn.places` and `vpn.servers` rows as built; the exit is the saved one.
- 3.16: `session {ready, locked, sleeping, resumed?, compositor}`; locked from Hyprland's lock
  notifier (any ext-session-lock locker) or a locker of core's.
- 3.17: `record` has `beat`. 3.21: SVG thumbnails by `rsvg-convert`, the rest by `ffmpeg`.
- 3.22: `emoji.kaomoji` (list) and `emoji.kitchen` (state) added; `emoji.mixes/GLYPH` not built.
- 3.24: `inbox.bar` added; `inbox.call` is `{on: false}` when there's none; the Demo daemon is
  listed in dev and test.
- 5.1 / 5.2: crates as built (sha1 0.11, jiff, num-bigint; no ureq yet, no image, iCal or RRULE
  crate); 8.1: a dev core's state and cache dirs are its own, readers of the user's files ask for
  the user's (`options::user_dir`).
- 9: questions 3, 4 and 9 decided.

### Changes after building (2026-11-15, P2c: the inbox's read side)

- 3.24: the read side is built (see its "As built (read side, P2c)"): `inbox.overview`, `inbox.recent`,
  `inbox.chats/peek` and `inbox.chats/VIEW[/LIMIT[/archived|/search/Q|/folder/N]]` (was `inbox.chats/SVC`),
  `inbox.thread/SVC/CHAT` with a state companion `inbox.chat/SVC/CHAT`, `inbox.status`, the `inbox` event
  channel; commands `inbox.more`, `inbox.reload`, `inbox.attend`, `inbox.call_method` (reads only).
- 3.24: a thread's rows are not a "window of the newest 50": they are what today's Thread holds (the first
  page of 40, older pages as the ui scrolls up), as its widget list has them.
- 9.2 decided: the ui reaches the inbox daemons only through core.

### Changes after building (2026-11-15, core small items)

- 3.0: `spawn` is a module of its own (`--allow spawn` lifts observe mode for it alone); `spawn.cmd` takes
  `app?: b` (through uwsm-app, as the Python's launch(app=True)) and `token?`; `terminal` implies `app`.
  2026-11-23: core starts apps in their own scope itself; uwsm-app is no longer on its launch path
  (see "As built (core small items)").
- 3.9: `audio` had `settings: b` (Sound Settings…: pavucontrol); gone 2026-11-17, the panel does its work.
- 3.22: `emoji.table` rows have `mix: b` (the ⌃K hint); `emoji.mixes/GLYPH` rows are `{id, partner, name,
  path?}`; `emoji.place {width, height, typed?}` -> `{monitor, x, y, origin: [x, y]}` (read-only, so a dev
  core answers it); `emoji.sticker {id}` -> `{path}` downloads (acts).

### Changes after building (2026-11-16, launcher Things, power details)

- 3.19: the Things come from the other modules' topics and follow them while the launcher shows;
  `launcher.activate` is built for Things and a project's Shift+Enter (see 3.19 "As built").
- 3.19: `launcher.results` has `rev` and `armed`; `launcher.things` (read) lists the Things.
- 3.6 / 3.8 / 3.15: `wifi.networks` rows have `connected`; state `bluetooth.paired`; `vpn` has
  `target`, `target_title`; `vpn.places` also while `launcher` shows, country rows have `cc`.
- 3.0: `spawn.cmd` takes `folder` (with `terminal`). 3.14: `power.details_open` (see 3.14 "As built").

### Changes after building (2026-11-16, acting: wifi, bluetooth, inbox)

- 3.6: `wifi.power|scan|join|disconnect|forget|autojoin` act; `wifi.join` → `{joined, error?}`;
  rows have `joining`, `asking`, `error?`; state `error?`. 3.8: `bluetooth.power|connect|
  disconnect|pair|forget|cancel_pair` and the front door's by-name form act; rows have `busy?`,
  `error?`. 3.24: the inbox's acting half (see its "As built (acting)").

### Changes after building (2026-11-16, the inbox conversation)

- 3.24: formatted message rows, forum topics, folders, the formatted reads and the rest of the
  inbox's acting verbs (its "As built (conversation)").

### Changes after building (2026-11-16, the everyday acting verbs)

- 3.4: `--allow notify` makes a dev or test core serve `org.freedesktop.Notifications` (taking it
  from the Python server, which gets it back when core goes).
- 3.9 / 3.10 / 3.11 / 3.13 / 3.19 / 3.21 / 3.22: acting verbs built (each section's "As built
  (acting)"). 2.4: a module may exempt a verb from latest-wins (the OSD's key presses).

### Changes after building (2026-11-16, the everyday acting verbs, part 2)

- 3.2: `hypr.focus_window`, `hypr.focus_workspace`, `hypr.run_binding` act (Lua requests).
  3.3: nothing to build: Hyprland's own gesture switches the workspace.
- 3.19: every row acts; new `launcher.set_timer {kind, label, length, due}` (a new timer's row),
  and `launcher.ring {id}`, `launcher.snooze {kind, label}`, `launcher.cancel_timer {id}` act.
  Timers ring through `mars-core-ctl --dir CORE_DIR call launcher.ring` (9 Q8's recommendation).
- 3.10: `display.brightness {step}`, `display.kbd`, `display.boost` act. 3.13:
  `media.lyrics_retry`. 3.21: `clipboard.delete`, `clipboard.copy {text}`. 3.22: `emoji.tone`,
  `emoji.paste_sticker {id, copy?}`.

### Changes after building (2026-11-16, power, VPN and hotspot act)

- 3.14: `power.mode|limit|full_once|firmware` act. 3.15: every vpn verb but `vpn.import` acts;
  `vpn` has `busy`, `killswitch_busy`, `error`. 3.7: `hotspot.*` act (the hub routes them to
  `wifi`), topic `hotspot`; `util.qr` is `hotspot.qr` (the ui's hotspot page sends that).

### Changes after building (2026-11-16, calendar acts)

- 3.20: `calendar.add|remove|join` act (its "As built (acting)"); the state has no `add`.

### Changes after building (2026-11-18, Zen pages in the launcher)

- 3.19: `page:URL` rows, Zen's bookmarks and history (its "As built (2026-11-18, Zen pages)").
- 3.19: `tab:PID:ID` rows, Zen's open tabs, and `launcher.focus_tab {zen, tab}` (its "As built
  (2026-11-18, Zen tabs)").

### Changes after building (2026-11-18, Steam games in the launcher)

- 3.19: `steam:APPID` rows, the games Steam has installed (its "As built (2026-11-18, Steam
  games)").

### Changes after building (2026-11-18, game mode)

- 3.1e: new module `gamemode`: state `gamemode`, command `gamemode.set`.
- 3.2: `hypr.active` has `pid`.
- 3.4, 3.14 and `clicks` follow `gamemode` (3.1e "Followers").

### Changes after building (2026-11-19, game mode's launch options)

- 3.1e: `gamemode.steam`, `gamemode.launch_options {on}`, `gamemode.recount` (its "As built
  (2026-11-19, launch options)").

### Changes after building (2026-11-19, fonts)

- 3.1f: new module `fonts`: states `fonts.catalog` and `fonts`, commands `fonts.set` and
  `fonts.choose`.

### Changes after building (2026-11-19, arrangement)

- 3.1h: new module `arrangement`: state `arrangement`, commands `arrangement.place`, `.main`,
  `.use`, `.set`, `.profile`, `.profile.choose`, `.keep`, `.revert`, `.choose` (and
  `.answered`, the new-screen note's answer); error codes `unknown_thing`, `last_screen`,
  `trying` (2.4).
- 3.4: `notify` also holds new notes while `arrangement` mirrors and its
  `quiet_while_mirroring` is on (3.1h "Followers").
- 3.1a: the settings module also tells `arrangement.revert` whenever it finds no Settings window.

### Changes after building (2026-11-19, camera)

- 3.1g: new module `camera`: state `camera`, commands `camera.set`, `camera.preset`,
  `camera.save`, `camera.forget`, `camera.arrange`; error code `exists` (2.4).

### Changes after building (2026-11-20, the lock screen's unlock)

- The locker is mars-ui itself (ext-session-lock), not its own process; the `locker` role stays
  unused. New module `lock` (its CONTEXT.md): state `lock {checking, fingerprint}`, command
  `lock.check {secret}` (PAM service `mars-lock`; refusal `msg` is PAM's own words), events on
  `lock.events`: `lock.matched`, `lock.missed {message}`. The fingerprint reader runs while the ui
  shows `unlock`.
- 3.3: every `gesture.rise` message carries `super: b` (SUPER held on any keyboard when the
  swipe began). SUPER + four fingers down draws the lock over the desktop.
- 3.16: `session` also carries `compositor_locked: b` (the compositor's lock alone, whoever
  holds it): a ui starting while it is on takes the lock over at once.

### Changes after building (2026-11-20, windows)

- 3.1i: new module `windows`: state `windows`, command `windows.set` (spacing, focus follows
  the pointer, the mars-press dent).

### Changes after building (2026-11-20, phones and tablets)

- 3.1j: new module `link`: state `link`, commands `link.pair`, `link.answer`, `link.cancel`,
  `link.forget`, `link.ping`.
- 3.1a: the settings module also tells `link.cancel` whenever it finds no Settings window.

### Changes after building (2026-11-25, looking for a device again)

- 3.1j/3.1k: every device row in `link` and `link.devices` has `look: ""|"looking"|"not_found"`;
  new command `link.look {key}` (mars-link's `LookNow()`).

### Changes after building (2026-11-20, devices in the arrangement)

- 3.1h: `arrangement` has `devices` (linked phones and tablets beside the screens, from
  mars-link's `Pointers`), `arrangement.place` also takes a device's id, new command
  `arrangement.device {id, pointer}`; core tells mars-link where they sit (`PlacePointers`).

### Changes after building (2026-11-22, last-known screens)

- 3.1h: `arrangement` has `paired` `[{id, screen, face}]`: every paired device whose screen
  mars-link kept (`Screens()`), linked or not. A device's `detail` is gone: the UI words `link`
  and `route`. `link.devices` takes `screen` and `face` from `paired` when the device has no
  `devices` row.

### Changes after building (2026-11-24, explorer core audit)

- 3.1q: held `explorer.show` requests no longer expire after 5 s; they wait while the window
  process runs. `explorer.ready {windows}` must be `files-PID-`. FileManager1 is asked for
  without `DoNotQueue` and `owned` follows the name; a dev core with `--allow explorer` keeps
  the dev name.

### Changes after building (2026-11-24, explorer clipboard)

- 3.1q: `explorer.leaving` carries `offer?` (the window process's files offer, with its `mark`)
  and core sends it on as `ui.keep_files` on the `ui` channel, so a copy outlives the explorer
  process; a hand-over overtaken by a newer one is not sent. `explorer.pasting {job, types}`
  comes as a paste of a cut starts its move; core sends `ui.drop_files {types}` when that move
  ends `done` without problems, so a kept cut is not offered after its files moved, even when
  the pasting process died mid-move.

### Changes after building (2026-11-23, explorer)

- 3.1q: the window process says `explorer.ready` once it follows the events channel (core can't
  see a client's subscriptions), and `explorer.leaving` as it exits, so a request in between
  starts a new process instead of reaching one that is going away.
- 3.1q/3.1s (2026-11-24): `explorer.ready {windows}` names the prefix of this process's window
  tokens (unique per process). When the process leaves or ends, core sends
  `fileops.windows_gone {prefix}`: a job tagged with such a window no longer asks anyone.

### Changes after building (2026-11-22, files)

- 3.1l differs from the first spec: `files.pick` takes `pick?: s` and `files.pick_cancel {pick}`
  names it; `files.search/FILTER/PATH/QUERY` carries the folder; `files.recent` and
  `files.search` rows have `id` = full path, and recents end with `{id: "", partial: true}` when
  a device scan hit its limit; prompt rows carry `order` and `hidden`; `save_many` paths are
  joined by core; start folder order is `file`, remembered, `folder`, Downloads/Documents, Home;
  `choices` answer as `[[id, value]]`; place `glyph` is a word.

### Changes after building (2026-11-23, GLib launches)

- 3.0: new command `spawn.adopt {pid, desktop_file}` (see 3.0 "As built").

### Changes after building (2026-11-23, handlers)

- 3.1o is new. `spawn.app` takes `files: [absolute path]`, appended after the id.

### Changes after building (2026-11-23, drives)

- 3.1p differs from the explorer spec: internal drives' `HintSystem` doesn't hide them (UDisks2
  sets it on every non-removable drive); system partitions are told by mount point and
  partition type. Eject also locks unlocked LUKS partitions before power-off. `needs_login`
  carries `{asks, again}`. Glyphs `card` and `disc` are new words.

### Changes after building (2026-11-22, the Devices panel redesign)

- 3.1k: `link.devices` lists paired devices out of reach after the linked ones; each device has
  `reachable`, `seen`, `temperature`, `hot`, `pointer` and `blocked`; the top-level
  `pointer_sharing` is gone; `link.pointer` takes `{key, on}`.

### Changes after building (2026-11-21, a device as a display)

- 3.1h: each `arrangement` device has `display {able: b, state: "off"|"starting"|"on"|"paused",
  detail: s}` from mars-link's `Displays` (`able` false and state "off" when it has no row or
  is older); new command `arrangement.display {id, on: b}` → `{}` once mars-link took
  `SetDisplay`. `unknown_thing` when the id is no shown device; mars-link's refusal is
  `failed` with its words. Acting; nothing is saved.

### Changes after building (2026-11-21, the pointer without a route)

- 3.1h: each `arrangement` device has `bluetooth: "off"|"unpaired"|"paired"|"reachable"` (from
  mars-link's `Pointers`, whose row gained a last string), `pointer_able: b` (a cable or
  Bluetooth route exists), `pointer_note: s` (why not, "" when able), `can_pair: b` and
  `pair_asked: b`; `pointer` still holds the saved choice. New command
  `arrangement.pair_bluetooth {id}` → `{}` once mars-link took `PairBluetooth`; `unknown_thing`
  for an id that is no shown device, `unavailable` when mars-link answers false, `failed` on a
  call error. Acting; nothing is saved.

### Changes after building (2026-11-23, Bluetooth audio from a phone)

- 3.1h: each `arrangement` device has `bluetooth_paired: b` (`bluetooth` is "paired" or
  "reachable") and `bluetooth_audio: b` (mars-link's `BluetoothAudio()` lists the device; a
  service without that method reads as none). `arrangement.device` also takes
  `{id, bluetooth_audio: b}` (when `pointer` is absent) → `{}` once mars-link took
  `SetBluetoothAudio`; `unknown_thing` for an id that is no shown device, `unavailable` when
  mars-link answers false (no Bluetooth route running, or no bond claimed), `failed` on a call
  error. Acting; the topic follows mars-link's `PointersChanged`.

### Changes after building (2026-11-24, chained devices)

- 3.1h: a device can sit against another device (phone | tablet | laptop). Each `arrangement`
  device's `beside` is now `{kind: "screen"|"device", id}`, what its place hangs on (a parent
  that is away is skipped). `arrangement.place` with a device's id lands against a lit screen or
  another device, never against one hanging from the dropped device. A device reached through
  one whose `pointer` is off has `pointer_able` false and that in `pointer_note`. arrangement.toml
  gains `beside_device = "KEY"` beside the old `beside = "SCREEN-ID"`.

### Changes after building (2026-11-20, installing the app from the laptop)

- 3.1j: `link.pair` answers at once and the code's `rows` are redrawn when the service sends a
  new code; new `setup` in the state, commands `link.setup` and `link.setup_stop`;
  `link.cancel` also closes a setup network this core opened.

### Changes after building (2026-11-23, a dead direct group)

- 3.1j: `link` gains `group`: null while no group runs, else `{state, detail}` from mars-link's
  `GroupState()` ("starting", "on", "waiting", "error"; `detail` is the group script's words,
  e.g. "Can't share channel 149"), following its `GroupStateChanged` signal.

### Changes after building (2026-11-21, camera capture)

- 3.1g: commands `camera.snap` (a photo, answers `{path}`) and `camera.record {on, keep?}` (a
  clip with sound, `{path}` when kept) for the Inbox's camera; `recording: b` in the `camera`
  state.

### Changes after building (2026-11-18, Gmail in the inbox)

- 3.24: Gmail (its "As built (Gmail)"): `ask: "sign_in"` on account rows, `inbox.account_sign_in`,
  the `mail` object on a mail thread's rows, `inbox.reply`, `inbox.attachment`, `inbox.original`.

### Changes after building (2026-11-18, Gmail's labels, search, drafts and new mail)

- 3.24: its "As built (Gmail, part 2)": a mail's `quote`, Gmail's folder pills ("Inbox",
  `label`), `inbox.chats/SVC/LIMIT/find/Q`, the overview's `finds` and `compose`, the chat state's
  `labels`, chat rows' `draft`, `inbox.label`, `inbox.draft`, `inbox.save_draft`,
  `inbox.drop_draft`, `inbox.compose`, `inbox.people`.

### Changes after building (2026-11-23, trash view)

- 3.1n `trash` built: rows also carry `trash`, `trash_name`, `device`, `inode` (for restore and
  purge); the summary carries `truncated`; `drive` is the top's folder name until `drives`
  gives labels.

### Changes after building (2026-11-23, fileops undo, journal, summary, arriving rows)

- 3.1s `fileops`: `fileops.continue` answers `{job}` (the same id); `fileops.undo` takes `window`
  alone for the newest token, undoes replaced files, new folders and new files, and offers
  a confirm-then-delete token for `no_trash` copies (2026-11-23, undo gaps); `interrupted` rows name unfinished sources as `cut_off`.

### Changes after building (2026-11-23, file clipboard)

- 3.1s: `fileops.clip` and `fileops.clipped` built. The ui owns the selection (Qt's own
  clipboard), core only writes and reads the bytes; no data-control client in core. Paths
  inside archives aren't offered yet (no archive support).

### Changes after building (2026-11-23, restore and purge)

- 3.1s: `fileops.restore` and `fileops.purge` built. They take the trash rows' `trash`,
  `trash_name`, `device`, `inode` (not paths) and refuse an item whose dev+inode changed.
  Emptying is `fileops.purge {all: true}` or `{trash}` with its own job kind `empty`. New
  problem codes `changed` and `no_original`. Restore clashes use the one `clashes` ask; restore,
  purge and empty jobs have no undo (`undo: null`).

### Changes after the trash audit (2026-11-24, trash places)

- 3.1l, 3.1n, 3.1s: one classifier says where things go and which trashes exist. A place
  with no Trash (FUSE, network, gvfs, virtual) is the new code `no_trash_here`; a trash
  already left on a FUSE or network mount is still listed, restored and emptied. Every other
  refusal stays `no_trash`: inside a Trash ("it is already in the Trash"), holding the
  Trash, a read-only drive, no mounted drive. Only `no_trash_here` may lead the ui to offer
  deleting forever.
- 3.1l: a `files.trash` refusal carries `detail.refused` (indices into `paths`). 3.1s: job
  rows carry `forever` (a single-use token, only for the job's own window, that deletes for
  good what couldn't go to the Trash, each item only while it is the same one) and
  `trashless` (how many items it holds); an undo's leftovers moved from `undo` to `forever`.
  A check that doesn't answer in 2 s holds its FUSE/network mount: later checks touching it
  answer `unavailable` at once until it returns. An empty goes trash by trash (home, drives, then
  leftover trashes) and skips a leftover trash whose drive doesn't answer in 2 s with an
  `unavailable` problem.

### Changes after the merge review (2026-11-24, fileops retry and sweep)

- 3.1s: `fileops.retry`/`continue` keep the row until the check answers (an error leaves it
  as it was) and refuse a second press or a `dismiss` meanwhile; a retry first removes what
  an earlier run of the job left. An `interrupted` row can carry `kept_both` (a file set aside
  mid-move or mid-replace whose name was taken since) or `cut_off` on a cut name.
  `new_folder`/`new_file` on a place that hasn't answered yet are `unavailable` at once.

### Changes from the explorer UX pass (2026-11-25)

- 3.1s: `fileops.permissions` with `recursive` keeps running on a file that had any execute
  bit (owner, and the classes that read); before, every file lost execute.

Names used below: **core** = the Rust daemon `mars-core`; **ui** = the bar and panels process;
**locker** = the ext-session-lock process; **ctl** = `mars-core-ctl`, a small command line client.

---------------------------------------------------------------------------------------------------

## 0. The decisions in short

1. Transport: core's own Unix stream socket, **one JSON object per line** (not length-prefixed),
   one connection per client, everything on it in one order.
2. Four kinds of topic: `state` (an object; changes are JSON merge patches), `list` (rows with ids;
   changes are index operations the core computes by diffing), `stream` (latest value only, may
   drop), `events` (moments, no state). Every topic starts with a snapshot.
3. Commands carry an id and get exactly one reply. A command's state changes are sent **before**
   its reply. Commands without an id are fire-and-forget (sliders, typing).
4. Binary data travels as **file paths** (cache files, or files in `$XDG_RUNTIME_DIR/mars/`). No fd
   passing in version 1. The lock screen's frames are designed out: the locker draws its own Now Bar
   from core's topics.
5. Prompts (polkit, Wi-Fi passphrase, Bluetooth codes) are **rows of a list topic**, not events, so
   a ui that restarts sees them again.
6. The ui tells core which surfaces are shown (`ui.shown`). That replaces the `<panel>.open` files
   and decides today's "only while the panel is open" behaviours.
7. Core owns the old front door `$XDG_RUNTIME_DIR/mars-shell.sock` with the same word format, so
   key bindings, scripts, setup.sh and mars-dictate keep working unchanged.
8. Core: tokio on one thread, no blocking calls on it, blocking work on a small pool, every module
   supervised (a panic restarts that module only).
9. The Python power and VPN daemons and the two hotkey services fold into core. The inbox daemons
   stay separate processes; core bridges them. Root helpers stay as they are.

---------------------------------------------------------------------------------------------------

## 1. Transport and wire format

### 1.1 What the link must carry

| need | size and rate today | notes |
|---|---|---|
| bar state (workspaces, Wi-Fi, sound, battery, VPN, media title, Claude, inbox count) | a few KB, a handful of changes a second at most | must be right at first frame after connect |
| key press -> OSD | 1 message per key, held keys repeat ~30/s | must stay in order (`osd/panel.py:141-154`) |
| typing in the launcher -> rows | 1 query per key, at most 8 rows back | Python ranks on every key, 1-10 ms |
| notification list | up to 50 rows, pictures | pictures are big (screenshots) |
| chat thread | thousands of messages, paged 50 at a time | daemon already pages (`ListMessages(chat, before, limit)`) |
| clipboard history | unbounded, all rows built today | ~400 chars preview each |
| emoji table | 1,923 + 150 rows, static | |
| visualiser | 5 floats at 20 fps | only while shown and playing |
| touchpad swipe | ~100-125 updates/s during a swipe | lossy is fine, latest wins |
| dictation level | ~31/s | lossy |
| album art, avatars, thumbnails, stickers | files already on disk or downloaded to a cache | |
| call video | H.264 in named pipes made by the inbox daemon | the ui decodes |
| lock screen Now Bar | today: ARGB frames in a shared file to hyprlock | gone: the locker draws itself |
| prompts with secrets | polkit password, Wi-Fi passphrase, PIN | same uid only |

### 1.2 The options

**(a) Own Unix socket, line-delimited JSON** (my pick; a sharpened form of your leaning).
**(b) D-Bus on the session bus** (`org.mars.Shell1`, zbus in core, QtDBus or zbus in the ui).
**(c) varlink** (JSON over a Unix socket with an interface language; systemd ships `varlinkctl`).
**(d) Hybrid**: D-Bus for scripts and third parties, own socket for the ui.

| judged by | (a) own socket, JSON lines | (b) D-Bus |
|---|---|---|
| QML / C++ | `QLocalSocket::readLine` + `QJsonDocument::fromJson(...).toVariant()`; one generic `QQmlPropertyMap` per state topic and one generic `QAbstractListModel` per list topic. About 400 lines of C++, no per-topic code | QtDBus has no QML side; nested `a{sv}` / `aa{sv}` need hand-written `QDBusArgument` demarshalling per shape; lists would need per-row objects (ObjectManager) or custom signals. More glue than (a), not less |
| Rust | serde types shared with core through one crate (`mars-core-proto`), so ui and core agree at compile time | zbus proxies are typed and pleasant; equal |
| order of state and events | one stream per client, total order; snapshot and later patches cannot cross; "effects before reply" is a rule core keeps | D-Bus keeps order per sender connection too. But subscribe-then-GetAll races unless done with care, and there is no snapshot+patch idea |
| big lists that change by bits | list ops (insert/remove/update/move by index), computed by core; map 1:1 onto `beginInsertRows` and `gio::ListStore::splice` | nothing built in; we would design the same ops as signals |
| binary | file paths (QML `Image { source }` and GTK `Picture` load paths natively); fds possible later with native code | `ay` and Unix fds built in. A real plus, but nothing in 1.1 needs it |
| latency | one hop, no broker (expected tens of microseconds; measure M2) | two hops through dbus-broker (expected ~2-4x of (a); both far below a frame) |
| start-up | connect + hello + snapshots, expected under 5 ms | connect + Hello + AddMatch + GetAll per object, similar order |
| shell testing | `nc -U $XDG_RUNTIME_DIR/mars/core.sock`, type one line; `jq` to read | `busctl`, `gdbus`, `d-spy`, introspection: better than (a) |
| who may connect | socket in a 0700 dir + `SO_PEERCRED` uid check; roles; one ui at a time | any process of the user on the session bus; same trust level |
| dev instance beside the live shell | another socket path | every bus name and every client must be renamed |
| stale ui | `hello` carries `proto`; mismatch -> `bye`, ui exits with a known code | interface name `org.mars.Shell1` -> `Shell2`; clean `UnknownInterface`. A plus for (b) |

(c) varlink: the right shape, but a varlink connection carries one call at a time; a streaming
("more") reply occupies the connection, so several subscriptions need several connections and the
single ordered stream is lost. No Qt client. Rejected.

(d) Hybrid: not now. If scripts outside this repo ever need core, a thin D-Bus facade can be
added as one more client of the hub without touching the ui protocol.

### 1.3 Decision

Own Unix stream socket, one JSON object per line, topics with snapshot-then-changes, commands with
ids and replies, events, and binary data as file paths. It is less glue than D-Bus on the Qt side
(where nested variants hurt most), it gives an atomic snapshot and coalescing under load which D-Bus
cannot, and it keeps a dev core next to the live shell trivially apart.

Where I changed your leaning:
- **Lines, not length prefixes.** Compact JSON never contains a raw newline, so `\n` is a safe
  frame end; it makes `nc -U` + typing a test, and `QLocalSocket::readLine` / `BufRead::read_line`
  the parsers. Limit: 16 MiB per line; longer closes the connection.
- **No fd passing in version 1.** `QLocalSocket` cannot pass fds without native `recvmsg` code, and
  nothing needs it once the locker draws its own Now Bar and the visualiser is 5 floats.
- **Core computes list diffs.** Modules publish whole values; the hub turns them into merge patches
  and keyed list ops. Modules stay simple; ui models get minimal changes.
- **Lossy `stream` topics** for swipe, wave and mic level, so a busy ui never queues stale frames.
- **The "one ordered stream" is not the main win** (D-Bus also orders per connection). The wins are
  the atomic snapshot, coalescing under back-pressure, and simple generic models in both toolkits.

### 1.4 What would change it

- A measured need to move large binary data at frame rate (live window thumbnails, call video
  through core): add an fd side channel or a shared-memory ring next to the socket, keep the rest.
- M1 below fails (largest snapshot decodes slower than 5 ms p95 in the ui): switch the encoding to
  CBOR (Qt has `QCborValue`, Rust has CBOR crates) with length-prefixed frames, negotiated in `hello`
  (`"enc":"cbor"`). Topics, ops and semantics stay.
- Programs outside this repo needing to call core: add the D-Bus facade of (d).
- The inbox daemons folding into core and having to serve many clients: revisit (d).

### 1.5 Measurements to take (before or during the first night; median, p95, worst of 5 runs)

- **M1 encode/decode**: serde_json encode and Qt `QJsonDocument::fromJson`+`toVariant` decode of
  (i) the real `cliphist list` output as list rows (expect a few hundred KB), (ii) a 2,000-row
  synthetic launcher list, (iii) the emoji table, (iv) one small patch. 200 runs each. Budget:
  largest snapshot under 5 ms decode, a small patch under 50 microseconds.
- **M2 round trip**: `core.ping` command to `ok`, 10,000 times, idle and under load (one busy loop per CPU);
  and the same through a zbus method call via dbus-broker for comparison. Budget: p99 under 1 ms.
- **M3 key to pop-up**: timestamp in `mars-shell-send`, at core receive, at `osd.show` send, at ui
  receive. Budget: under 2 ms added over today.
- **M4 idle wake-ups**: core with ui connected, 10 min idle, `/proc/<pid>/task/*/sched` switches.
  Budget: only module timers (power 30 s, VPN 10 s while connected, watchdog 7.5 s).
- **M5 memory**: core PSS idle and with every topic subscribed. Today's Python daemons are the bar.
- **M6 connect burst**: hello to all bar snapshots received. Budget: under 10 ms.

---------------------------------------------------------------------------------------------------

## 2. The protocol

### 2.1 Socket, roles, framing

- Stream socket `$XDG_RUNTIME_DIR/mars/core.sock`, directory mode 0700, socket 0600. Core checks
  `SO_PEERCRED` uid equals its own and closes otherwise. Path override: `MARS_CORE_DIR`.
- Front door (old): datagram socket `$XDG_RUNTIME_DIR/mars-shell.sock`, owned by core (2.10).
- Both are systemd socket units (`mars-core.socket`), so a client that connects before core runs
  waits in the kernel backlog, and a key press during a core restart is not lost.
- One JSON object per line, UTF-8, `\n` ends a message. Every message has `"t"`.
- Integers above 2^53 travel as strings (QML numbers are doubles). All ids are strings.
- Times: wall clock as `ts` = integer ms since the epoch; durations as float seconds.
- Paths are strings in one encoding (`util/wire_path.rs`). The modules that carry file paths
  use it everywhere (commands, replies, rows, topic segments, helper calls, journal): `files`
  (picker and portal answers included), `fileops`, `trash` and `explorer` (FileManager1). Other
  modules' paths (settings, theme, camera, ...) are plain UTF-8 text. A path that is valid UTF-8 is itself; any other is a
  NUL (`\u0000`, which no path holds) then its bytes, `%` and each byte of a broken UTF-8
  sequence written `%XX` (`/a/caf\xe9 %.txt` → `"\u0000/a/caf%E9 %25.txt"`). Core accepts any
  `%XX` after the NUL. The ui passes paths and ids back as they came and shows `name` (U+FFFD
  where a byte isn't UTF-8); it never builds a path from a shown name or joins a typed name to
  a path (a save answer sends the folder and the name apart). `Shell.parentPath`/`pathWithin`/
  `shownPath` (ui) read the same encoding byte for byte; `shownPath` puts one U+FFFD per
  maximal invalid run, exactly as core's `to_string_lossy` does for `name`.
- Roles: `ui` (one at a time; a new one replaces the old: `bye why=replaced`), `locker` (one),
  `ctl` (any number: ctl, scripts, tests). Only `ui` may answer prompts. Only `ui` gets `ui.*` events.

### 2.2 Handshake and version check

```
-> {"t":"hello","proto":1,"role":"ui","build":"3f2a9c1","pid":4242}
<- {"t":"welcome","proto":1,"build":"3f2a9c1","session":"8c1e…","profile":"live",
    "topics":[{"name":"audio","kind":"state"},{"name":"notify.list","kind":"list"}, …]}
```
- `proto` is one integer. It bumps only for breaking changes. Additions (new topics, fields,
  commands) never bump it; both sides ignore unknown fields, and core answers unknown commands with
  `err unknown`.
- Mismatch: `<- {"t":"bye","why":"proto","proto":2}` and core closes. The ui exits with **status
  3**; its unit has `RestartPreventExitStatus=3`, so it does not restart-loop. Core posts one
  notification: "The shell's UI is older than its core · Super+Shift+R updates both". setup.sh
  restarts core first, then the ui, so this only shows if a build failed half-way.
- Same `proto`, different `build`: logged once, works.
- `session` changes when core restarts. A ui that sees a new session must re-send `ui.shown` and
  forget everything it cached (it gets fresh snapshots anyway).

### 2.3 Topics

Kinds:

| kind | value | change message | on subscribe |
|---|---|---|---|
| `state` | one JSON object | `set`: a JSON merge patch (RFC 7396: objects merge, `null` deletes a key, arrays are replaced whole) | `snap` |
| `list` | ordered rows, each an object with a string `id` | `list`: ops by index | `snap` |
| `stream` | latest value only | `val`; core keeps only the newest unsent value per client | `snap` (last value or null) |
| `events` | none | `ev` | nothing |

Names are `module.name`. A topic can take arguments as path segments, percent-encoded:
`inbox.thread/whatsapp/12036302%40g.us`, `calendar.events/2026-10-26/2026-12-06`. A topic with
arguments exists while someone subscribes to it, and core drops it (and its work) after the last
subscriber leaves.

```
-> {"t":"sub","id":"s1","topics":["audio","notify.list","osd"]}
<- {"t":"snap","topic":"audio","seq":1,"data":{"ready":true,"sink":{…},"source":{…}}}
<- {"t":"snap","topic":"notify.list","seq":12,"data":[{"id":"7","app":"Firefox",…}]}
<- {"t":"ok","id":"s1"}
<- {"t":"set","topic":"audio","seq":2,"data":{"sink":{"volume":0.5}}}
<- {"t":"list","topic":"notify.list","seq":13,"ops":[{"op":"insert","at":0,"rows":[{…}]},
                                                    {"op":"remove","at":50,"n":1}]}
<- {"t":"val","topic":"media.wave","data":[0.31,0.12,0.4,0.05,0.0]}
-> {"t":"unsub","topics":["notify.list"]}
```

- `seq` counts per topic per core session. The next change of a topic has `seq` one higher than
  the last. A client that sees a gap, or an op that does not fit (an `update` whose `id` differs
  from the row at `at`), sends `{"t":"resync","topic":"…"}` and gets a fresh `snap`.
- **A `snap` can come at any time** and replaces the topic's value (back-pressure uses this).
- List ops, applied in order, each index meaning the list as left by the ops before it:
  `{"op":"insert","at":i,"rows":[…]}`, `{"op":"remove","at":i,"n":k}`,
  `{"op":"update","at":i,"id":"…","set":{merge patch}}`, `{"op":"move","from":i,"to":j}`,
  `{"op":"reset","rows":[…]}` (core picks reset when it is smaller than the ops).
- Unknown topic: `err` with `code: "unknown"` and `detail.topic`.

### 2.4 Commands, replies, errors

```
-> {"t":"cmd","id":"c41","do":"wifi.join","args":{"network":"/net/connman/iwd/0/3/6d61…_psk"}}
<- {"t":"set","topic":"wifi.networks", …}          (its effects first)
<- {"t":"ok","id":"c41","data":{}}
<- {"t":"err","id":"c42","code":"failed","msg":"Out of range","detail":{"dbus":"net.connman.iwd.NotFound"}}
```
- `do` is `module.verb`. `args` is an object. Exactly one `ok` or `err` per command with an `id`.
- Without `id` (fire-and-forget): no reply. Used for high-rate input: `audio.set` while dragging,
  `launcher.query` per key. Core keeps **latest wins** per (command, target) for these, like today's
  OSD worker's `wanted` value (`osd/panel.py:145-150`).
- Replies can come out of order between modules; commands to one module run in the order sent.
- **Effects before reply**: everything a command changed that core knows of when it replies is
  sent before the reply. A ui that gets `ok` already has the new state.
- Error codes: `bad_request`, `unknown`, `not_found`, `busy`, `denied` (permission, or a dev core in
  observe mode), `unavailable` (backend not running: iwd, BlueZ, PipeWire), `timeout`, `canceled`,
  `failed` (the backend said no; `msg` is today's user-facing text), `internal`.
  **As built (camera):** `exists` (a name that is taken: `camera.save` with a built-in's name).
  **As built (files):** `exists` (a path that is taken: a pick's save answer without `replace`,
  `files.rename`, undo).
  **As built (arrangement):** `unknown_thing` (no connected screen has that id),
  `last_screen` (the change would leave no screen lit), `trying` (a risky change while another
  waits to be kept).
  `disconnected` is made up by the client for commands lost when the socket dropped.
- `msg` is the exact string today's panel shows for that error ("That password didn't work. Try
  again.", "Bluetooth is blocked (airplane mode?)"). The mapping lives in core, once.
- Timeouts are per command, matching today's D-Bus timeouts: default 30 s; `wifi.join` 180 s,
  `wifi.wps` 130 s, `bluetooth.pair` 150 s, `bluetooth.connect` 60 s, `inbox.*` file sends 300 s,
  commands that wait for a password (VPN import) none.

### 2.5 Events

`{"t":"ev","channel":"osd","ev":"osd.show","data":{…}}`. An event is self-contained (it carries
what it needs, it does not point into state). `channel` is the one it was sent on: a client hands
the event to that channel's subscribers, and a channel's name need not be its events' first word
(`settings.events` carries `settings.raise`). Events are for moments that mean nothing after a
reconnect: an OSD pop-up, "toggle this panel". Everything else is state, so a ui that reconnects
loses nothing.
Event channels are subscribed like topics (kind `events`): `osd`, `ui` (only to the active ui),
`session.events` (**As built:** was `session`; topics and channels share one name space, and
`session` is the state topic), `inbox` (**As built, P2c:** `inbox.signal {service, name, args}`, every
signal of the inbox daemons).

### 2.6 What the ui tells core

- `ui.shown {"surfaces":["bar","wifi","notifications"]}`: the full set, sent on every change and
  after every (re)connect. Released when the connection closes. Core uses it for every parity rule
  that says "while the panel is open": Wi-Fi passphrase asks, Bluetooth discovery and pairing
  prompts, toasts held back while the notification center is open, the Claude pop-up "covered",
  the power daemon's "panel open" (today `$XDG_RUNTIME_DIR/mars-shell/power.open`), media stream
  tracking and auto-sync, refresh of clock-dependent text.
- `ui.pref.set {key, value}`: the few view preferences that are stored today
  (`media.lyrics_open` -> `media.json`, `power.details_open` -> `power.json`), same files.
- The locker sends `ui.shown {"surfaces":["lock"]}`; `session.locked` follows from it.

### 2.7 Back-pressure

- Each client has one writer task and a queue of ready lines. Core never blocks a module on a
  client.
- Over 4 MiB queued: core stops queueing changes for `state` and `list` topics of that client and
  marks them dirty; `stream` values keep only the newest; events still queue. When the queue drains
  under 1 MiB, core sends one fresh `snap` per dirty topic. So a slow ui catches up with the present,
  not with history.
- Over 32 MiB, or a write blocked for 10 s: `bye why=lagging`, close. The client reconnects.
- Core reads each client's commands in order but runs slow ones as tasks, so one slow command does
  not hold up the next. A module's mailbox holds 64 commands; full means `err busy`.

### 2.8 Reconnects

- **Core restarts** (crash, update): clients see EOF. The ui keeps drawing its last state, marks it
  stale after 1 s (panels show their "loading" look), reconnects with backoff 50 ms doubling to 1 s,
  forever, sends `hello`, `sub` (all topics it had), `ui.shown`. Commands that were out fail locally
  as `disconnected`; the ui never re-sends them by itself. Socket activation means the reconnect
  usually just waits in the backlog.
- **Ui restarts**: core keeps all state. Things tied to the old connection end: discovery stops, the
  Wi-Fi ask is refused, holds are released. Prompts stay (2.9).
- The locker reconnects the same way; while core is down it shows the clock and the password field
  only (unlocking never depends on core).

### 2.9 Prompts: when core needs the user

Topic `prompts` (list). A row never contains a secret.

```
<- {"t":"list","topic":"prompts","seq":3,"ops":[{"op":"insert","at":0,"rows":[{"id":"p7",
    "kind":"auth","message":"Authentication is needed to run `/usr/bin/true' as the super user",
    "program":"/usr/bin/true","user":"u","as_other":null,"phase":"starting",
    "ask":null,"info":null,"error":null,"failed":0}]}]}
<- {"t":"list","topic":"prompts","seq":4,"ops":[{"op":"update","at":0,"id":"p7",
    "set":{"phase":"asking","ask":{"text":"Password","echo":false}}}]}
-> {"t":"cmd","id":"c9","do":"prompt.answer","args":{"id":"p7","text":"…"}}
<- {"t":"list", … "set":{"phase":"checking"} …}   <- {"t":"ok","id":"c9"}
<- {"t":"list", … "set":{"phase":"asking","error":"Incorrect password, try again","failed":1} …}
-> {"t":"cmd","id":"c10","do":"prompt.cancel","args":{"id":"p7"}}
```

Kinds: `auth` (polkit), `wifi.passphrase` (`network`, `name`, `note`), `bt.confirm` (`device`,
`name`, `code`), `bt.pin`, `bt.passkey`, `bt.passkey_shown` (`code`, `entered`), `bt.pin_shown`
(`code`), `files.archive_password` (`archive`, `name`; owned by `files` while browsing or
unpacking, by `fileops` for an extract job, then with the job's `window`; `phase` asking/checking,
`error` and `failed` after a wrong password; `prompt.cancel` leaves the archive `encrypted`; an
extract from an archive unlocked while browsing doesn't ask again). The `*_shown` kinds are
display-only; they end when BlueZ says so. The ui shakes on a rising `failed`.

What happens when there is no ui, or it goes away:

| kind | no ui connected | ui connected, surface not shown | ui leaves mid-prompt |
|---|---|---|---|
| `wifi.passphrase` | iwd gets `Canceled "not now"` (today's behaviour) | same, unless `wifi` is in `ui.shown` | ask canceled, join fails (today: closing the panel cancels) |
| `bt.*` | `Canceled "the panel closed"`; pairing only starts from a ui command anyway | same unless `bluetooth` shown | prompt canceled, `CancelPairing` (today's behaviour) |
| `auth` | wait 10 s for a ui (it may be restarting), then reply `Cancelled` to polkitd **before PAM starts**, so faillock does not count it | the sheet is its own surface; it shows | if PAM has not asked yet: cancel (free). If it has: keep the conversation 30 s for a ui to come back (the prompt is in its snapshot); after that cancel, which counts as one failed login. Logged loudly |

The PAM conversation (polkit helper) starts only once a ui is connected. Requests queue in the list
in arrival order; the ui shows the first (parity: `polkit/panel.py:128-148`).

### 2.10 The front door (key bindings and scripts)

Core binds `$XDG_RUNTIME_DIR/mars-shell.sock` (datagram, words joined by NUL, max 4096 bytes), the
same as today, so `mars-shell-send`, the shims, Hyprland bindings, setup.sh and mars-dictate do not
change.

| words | goes to | with no ui connected |
|---|---|---|
| `ping`, `--daemon`, empty | nothing | same |
| `toggle\|open\|close PANEL [ARGS]` | ui: event `ui.toggle\|ui.open\|ui.close {panel, args}` | core starts `mars-ui.service` and holds the message up to 5 s, then drops it (logged). Today the wrapper started a host cold and handed it the message |
| `send osd volume\|mic\|brightness\|player\|show\|level …` | core `osd` | the action happens, no pop-up (today's `mars-shell cli osd` fallback) |
| `send notifications dismiss-latest\|dismiss-all\|dnd …\|clear` | core `notify` | acts |
| `send bar toggle\|show\|hide` | ui (`ui.send {panel:"bar", args}`) | dropped |
| `send bar recording` | core `record` | acts |
| `send bluetooth connect\|disconnect\|pair\|forget WHO` | core `bluetooth` | acts (pair has no prompt surface: refused for code prompts) |
| `send dictate state\|level\|live\|learned\|done\|hide …` | core `dictate` | state kept; the pill shows if a ui connects while it is still live |
| `send setup step\|pause\|done\|problems EPOCH [TEXT]` | core `setup` | state kept; the ending becomes a notification if no ui showed it |
| `send sounds play EVENT` | core `sounds` | plays |
| `open setup` | core clears `setup.dismissed`, then ui | as `open` |
| `toggle\|open\|close settings` | core `settings` (starts, raises or closes the Settings process) | same |
| `send polkit preview` | ui | dropped |
| anything else | logged `unknown message` | |

Order: datagrams are handled in arrival order, so held keys stay in order. The CLIs that need an
answer (`mars-vpn status`, `mars-power mode`, `mars-media`, the timers' `ring`) use ctl over
`core.sock` instead (section 3, "Command lines").

### 2.11 Five flows

Volume key (core acts, ui shows):
```
Hyprland: mars-osd volume up -> datagram "send\0osd\0volume\0up"
<- {"t":"set","topic":"audio","seq":812,"data":{"sink":{"volume":0.5}}}
<- {"t":"ev","ev":"osd.show","data":{"kind":"level","icon":"audio-volume","control":"sink",
    "value":0.5,"before":0.45,"muted":false,"push":0,"number":true}}
```
Launcher typing:
```
-> {"t":"cmd","do":"launcher.query","args":{"gen":14,"text":"bri 40"}}
<- {"t":"set","topic":"launcher.results","seq":90,"data":{"gen":14,"pending":false,"rows":[
    {"id":"thing:display.brightness","title":"Brightness 62% → 40%","caption":"Display",
     "lead":{"glyph":"\udb80\udcde"}}]}}
-> {"t":"cmd","id":"c77","do":"launcher.activate","args":{"gen":14,"row":"thing:display.brightness"}}
<- {"t":"ok","id":"c77","data":{"close":true}}
```
A notification arrives (`notify-send` -> core's D-Bus server):
```
<- {"t":"list","topic":"notify.list","seq":40,"ops":[{"op":"insert","at":0,"rows":[{"id":"7",
    "app":"Firefox","group":"firefox","icons":["firefox"],"picture":"/run/user/1000/mars/notify/7-1.png",
    "summary":"…","body":"…","actions":[["reply","Reply"]],"default":true,"urgency":1,
    "code":null,"ts":1763100000000}]}]}
<- {"t":"list","topic":"notify.toasts","seq":9,"ops":[{"op":"insert","at":0,"rows":[{"id":"7"}]}]}
(6 s later, core: toast expires) <- remove from notify.toasts
-> {"t":"cmd","id":"c3","do":"notify.invoke","args":{"id":"7","key":"default","token":"<xdg-activation token>"}}
```
Wi-Fi join that needs a password: `wifi.join` -> iwd calls the agent -> core inserts a
`wifi.passphrase` prompt (only because `wifi` is in `ui.shown`) -> `prompt.answer` -> the join
command's `ok` or `err` comes when iwd's `Connect` returns.

Ui restart during a polkit prompt: the prompt row stays; the new ui subscribes to `prompts`, sees
`p7` in the snapshot with `phase: "asking"`, and shows the sheet again.

---------------------------------------------------------------------------------------------------

## 3. Module map

Notation: `s` string, `i` integer, `f` float, `b` bool, `ts` ms since epoch, `path` absolute path,
`T?` may be missing, `[T]` array, `a|b` one of. List rows always have `id: s`. "Shown" means the
surface is in `ui.shown`. Files keep today's paths and formats unless a row says "change".
A module that names no root need uses none beyond what the user already has (`wheel` for iwd,
BlueZ and the polkit rules; `input` for `/dev/input`; logind's session rights for brightness).

Strings: core makes every user-facing string that depends on system data (subtitles, error
lines, "Joining NAME…", ETA). Core never words an age: it publishes `ts` (ms since the epoch) and
the ui words it with `Format.ago`, which a minute tick keeps fresh. The same goes for byte sizes
and m:ss clocks that only the ui shows: core publishes the number, `Format.bytes` / `Format.clock`
word it. The ui also formats the bar's clock and the numbers it draws while the user drags.

Icons: core sends freedesktop icon names, or an ordered `icons: [s]` list of candidates, or an
absolute path. The ui picks the first its icon theme has (today's `has_icon` / `find_icon` chain).
Glyphs are sent as the exact Nerd Font code points today's shell draws.

### 3.0 `core` (the host part)
- Owns: `core.sock`, the front door, the hub (topics, diffs, fan-out), roles, `ui.shown`,
  `ui.prefs`, prompts list, module supervisor, sd_notify (READY, WATCHDOG every 7.5 s from the
  loop thread), the dev profile switch, `$XDG_RUNTIME_DIR/mars-core.pid`.
- Shared services used by modules (not topics): `apps` (desktop entries index, display names, icon
  candidates, `by_class`; inotify on the application dirs instead of `Gio.AppInfoMonitor`),
  `spawn` (launch in its own systemd scope with `LD_PRELOAD`/`PYTHONPATH` removed;
  `$TERMINAL` default `ghostty`; `XDG_ACTIVATION_TOKEN` when the ui gave one), `http` (ureq with
  User-Agent, timeout, 8 MB cap, replay dir for tests), `files` (atomic write via tmp+rename with a
  mode, `flock`), `bus` (session and system connections).
- State `core.info {proto: i, build: s, profile: "live"|"dev"|"test", started: ts}`.
  List `core.modules {id, status: "starting"|"running"|"restarting"|"crashed"|"off"|"observe",
  restarts: i, error: s?}`. List `prompts` (2.9). State `ui.prefs {key: value}`.
- Commands: `core.ping`, `ui.shown {surfaces}`, `ui.pref.set {key, value}`, `prompt.answer {id,
  text?, ok?}`, `prompt.cancel {id}`, `spawn.app {desktop_id, action?, token?}`,
  `spawn.open {uri, token?}` (its default app), `spawn.cmd {argv: [s], terminal?: b, cwd?: path}`.
  The ui never forks.
  **As built (core small items):** the spawn commands are a module `spawn` of their own (so `--allow
  spawn` lifts observe mode for them alone; in observe mode every one answers `denied` before its
  arguments are looked at). `spawn.cmd {argv, app?: b, slice?: s, terminal?: b, cwd?: path, token?: s}`: `app`
  runs ARGV in a new scope `app-DESKTOP-PROGRAM-HEX8.scope` (today's launch(app=True), which went
  through uwsm-app; `slice` puts it in that slice, a name ending `.slice`, instead of app-graphical), else as it is;
  `terminal` runs `$TERMINAL` (default `ghostty`) `-e ARGV` as an app (every terminal launch today is
  one), and with an empty argv just the terminal. `folder` (only with `terminal`, absolute) puts
  `--working-directory=FOLDER` after the terminal's name (the launcher's project in a terminal,
  projects.py terminal_in: `{argv: [], terminal: true, folder: PATH}`). `spawn.open {uri, token?}`
  (2026-11-23) opens URI in its default app, found as `handlers` finds it (3.1o): an absolute path
  or a local `file://` URI by the file's type (`inode/directory` for a folder), any other
  `SCHEME:` URI by `x-scheme-handler/SCHEME` (scheme lowercased). That app starts exactly as
  `spawn.app {desktop_id, files: [PATH or URI]}` would (scope named after the entry, launch
  placeholder). A path that doesn't exist is `not_found`. With no default app (or a relative path,
  or text that is no URI) `xdg-open URI` runs as an app, as before, found on PATH past
  `~/.local/share/mars/shims` (no xdg-open there is `failed`), because the shim there asks this
  command. The `xdg-open` shim
  (mars/.local/share/mars/shims, first on every app's PATH) sends `spawn.open` for one link or path
  (relative paths made absolute, `XDG_ACTIVATION_TOKEN` as `token`) and runs the xdg-open past
  its own folder when the core is down, answers `not_found`, or the arguments aren't one link or
  path; a core refusal other than `not_found` is exit 4 with the reason, as xdg-open's "action
  failed".
  `spawn.app {desktop_id, action?, files?, token?}` runs the entry's (or the action's) Exec line
  with its field codes expanded (one start per file for `%f`/`%u`), inside `$TERMINAL -e` for a
  Terminal=true entry, in its `Path`, in a scope `app-DESKTOP-ID-HEX8.scope` described as
  "Name - GenericName" with `SourcePath` the entry file, as `uwsm-app -- ID[:ACTION] FILE...` did.
  `not_found` for no such entry or action; `failed` for an Exec line that can't take the files.
  Every scope is in `app-graphical.slice`, made over D-Bus (StartTransientUnit) while the program
  is held before exec, so it never runs outside it; a refused scope is `failed` and nothing runs.
  Every start: setsid, stdio on /dev/null, cwd `cwd` or $HOME, no `LD_PRELOAD`/`PYTHONPATH`, no
  inherited `XDG_ACTIVATION_TOKEN`/`DESKTOP_STARTUP_ID` (the ui's `token` becomes
  `XDG_ACTIVATION_TOKEN`), a dev/test core's scratch XDG_STATE_HOME/XDG_CACHE_HOME given back as the
  user's; no parent-death signal; reaped by core. Reply `{}` once exec'd; a program that isn't there
  is `failed` "NAME: No such file or directory". `mars-app` (mars/bin) is the same launch from a
  key binding or a script.
  An entry with `DBusActivatable=true` whose bus name has a session service file or an owner
  (2026-11-24) is called on the session bus instead, as the Desktop Entry spec says:
  `org.freedesktop.Application` `ActivateAction` (action), `Open` (files, as URIs) or `Activate`,
  with the `token` in `platform_data` (`activation-token`, `desktop-startup-id`). Reply `{}` once
  the app answered; `failed` for an error or no answer within 15 s; a name nobody can take runs
  the Exec line as above. An action with files runs the Exec line.
  `spawn.adopt {pid, desktop_file: absolute path}` (2026-11-23) moves a running process that is
  about to exec an app into a new scope named after the installed entry whose file is
  `desktop_file` (the same unit, slice, description and `SourcePath` `spawn.app` gives it) and
  starts a launch for it (3.1t), as if core had started it. Core never runs, signals or reaps
  that process. `not_found` when no installed entry has that file; `failed` when the process is
  gone or the scope is refused. Reply `{}` once the scope's job is done. `mars-gio-launch`
  (src/mars-gio-launch, `GIO_LAUNCH_DESKTOP` for the session) sends it for every app GLib starts,
  with its own pid, then execs GLib's own helper.
- Events (`ui` channel, active ui only): `ui.toggle|ui.open|ui.close {panel, args: [s]}`,
  `ui.send {panel, args}`.
- Covers: host.md 3 (front door), 4.2 (marks), 2.1 (watchdog), system.md 6 "host / shared".

### 3.1 `theme`
- Owns: inotify watch on `~/.config/mars/theme/colors.css` (written by `mars-theme`).
- State `theme {mtime: ts, dark: b, colors: {name: "#rrggbb"}}` (`@define-color` lines parsed;
  `dark` from the luminance of `bg`, as the media panel decides today).
- No commands. Covers shared.md 1 (colour reload), host.md 4.2.
- **As built (Settings, 2026-11-17):** `theme` also has `scheme` and `accent` (from
  `~/.config/mars/settings.toml`). State `theme.schemes {schemes: [{id, name, colors, palette,
  wallpapers}], recolour}` from the repo's `theme/schemes/*.toml` and `base.toml`. Command
  `theme.set {scheme?, accent?}` (acting; writes settings.toml and publishes the new colours
  at once; mars-theme runs behind it, coalesced), `theme.preview {scheme?, accent?}` → `{colors, dark}`
  (nothing written), `theme.try`, `settings.save`, `settings.revert` (a tried choice lives in `<core dir>/trial-settings.toml` until `settings.save`). Schemes carry `tags`, `syntax`, `ansi`.

### 3.1b `portal` (2026-11-17)
- Serves `org.freedesktop.impl.portal.Settings` for xdg-desktop-portal (was the Python
  `mars-portal`): `org.freedesktop.appearance reduced-motion`, pulsed 1 then 0 after each theme
  apply so GTK 4 apps re-read their colours. State `portal {name, owned}`. Command
  `portal.pulse {}` (the theme module sends it), also FileChooser (3.1l). modules/CONTEXT.md has why.

### 3.1a `wallpaper` and `settings` (Settings app, 2026-11-17)
- State `wallpaper {origin, name, recolour, follow, busy, bytes}`. Commands `wallpaper.catalog
  {repo}` (`owner/repo` or `owner/repo/folder`) → `{pictures: [{name, url, bytes}]}` (GitHub, cached 7 days), `wallpaper.set
  {url|path, recolour}`, `wallpaper.follow {on}`, `wallpaper.choose {}` → `{path}` (portal),
  `wallpaper.thumb {url}` → `{path}` (a small JPEG, cached 10 minutes), `wallpaper.strength {value}`, `wallpaper.favourite {scheme, url, on}` (references only).
  Recolouring runs in the child `mars-recolour`. Exact shapes: modules/theme/CONTEXT.md, "Wire shapes".
- `settings.open|close|toggle {}` and the front door's `open|close|toggle settings`: core starts
  `mars-ui --app settings` (it says hello as `ctl`) or sends it `settings.raise` /
  `settings.close` on the `settings.events` channel. `settings.open {page?}` names a page key
  (`"activity"`, `"game"`, ...): core sets the state topic `settings.page {page, opens}` before
  it starts or raises the window, and the window shows that page (an unknown key changes
  nothing; no `page` leaves the window where it was or on its first page).
- `settings.commands {}` → `{groups: [{name, commands: [{name, summary, runs, usages: [{usage,
  description}]}]}]}`, reading: the terminal commands for the Learn > Commands page, read each
  time from the scripts in `$XDG_DATA_HOME/mars/bin` and the aliases in
  `~/.oh-my-zsh/custom/*.zsh` (modules/CONTEXT.md, "settings").

### 3.1c `sounds` (2026-11-18)
- State `sounds.catalog {events: [s], themes: [{id, name, sounds: [s]}]}` (the repo's
  `theme/sounds/*.toml`, freedesktop first, then by name). State `sounds {theme, volumes:
  {notifications: f, system: f}, picks: {event: id|"none"}, effective: {event: id|"none"}, defaults: {event: id|"none"},
  busy: [event], bytes: i}`.
- Commands `sounds.theme {id}`, `sounds.pick {event, id: s|"none"|null}` (both acting; they
  answer once the files are in place), `sounds.volume {group: "notifications"|"system", level: 0..1}`
  (acting; latest wins per group),
  `sounds.preview {event, id: s|"none"|null}` (plays; null is the effective choice),
  `sounds.play {event}` or `{file: path}` (other modules' `hub.tell`; no answer needed).
- Tells `clicks.set {key: Cuts|null, click: Cuts|null, volume}`, Cuts = `{press: [path], release:
  [path], space|enter|backspace|right: path}` (clicks/CONTEXT.md). Applied files in
  `~/.local/share/sounds/mars/` (a freedesktop sound theme for GTK). sounds/CONTEXT.md has the rest.

### 3.1d `apps` (2026-11-18)
- Other programs' options that mars-theme renders, kept in settings.toml. Today only the
  browser (Zen): table `[browser]`, keys `follow_theme`, `translucent` and `sites`, and table
  `[browser.site]`, one key per site id; all true when absent.
- State `apps {browser: {installed: b, follow_theme: b, translucent: b, sites: {on: b, list:
  [{id, name, on: b}]}}}`. `installed`: `zen-browser` is on PATH (looked up each time the state is
  published). `translucent` and `sites.on` are what mars-theme makes of them: false while
  `follow_theme` is off, whatever the file says. `list` is the repo's `theme/zen-sites/*.css`
  (found as the schemes are, theme/CONTEXT.md), sorted by name: `name` is the file's stem,
  `id` its lowercase, `on` that site's own key (kept while `sites` is off). The folder is
  watched, so a site file added or removed shows at once.
- Command `apps.browser {follow_theme?: b, translucent?: b, sites?: b, site?: {id, on: b}}` → `{}`
  once settings.toml (and a tried choice's file, while one is on) has them and the state shows
  them. At least one key; anything else is `bad_request`; a `site.id` not in `list` is
  `not_found` and nothing is written. Acting. A theme apply (coalesced, theme/CONTEXT.md) runs
  behind it: a running Zen takes the colours and the sites' styles at once; its window turns
  see-through or solid only at its next start.

### 3.1e `gamemode` (2026-11-18)
- While a game Steam started is the focused window, the shell does a few things, each a switch
  kept in settings.toml's `[game_mode]` (keys as in `choices` below; absent means the default).
  A window is a game's when its class starts with `steam_app_` (Proton) or its process descends
  from a Steam launch (gamemode/CONTEXT.md).
- State `gamemode {on: b, game: s?, holds_notifications: b, mutes_clicks: b, performance: b,
  choices: {hold_notifications: b, mute_clicks: b, keep_awake: b, performance_on_battery: b,
  upscale: b, render_scale: n, overlay: b}, upscaler_installed: b, overlay_installed: b}`.
  `game` is the window's title while `on`. Each of `holds_notifications`, `mutes_clicks` and
  `performance` is `on` and its switch (`performance` is `performance_on_battery`'s).
  `upscaler_installed`: GE-Proton's package is installed (`/usr/share/steam/compatibilitytools.d/
  proton-ge-custom`); `overlay_installed`: `mangohud` is on PATH. Defaults: the
  first three switches on, the rest off, `render_scale` 0.67.
- Command `gamemode.set {hold_notifications?, mute_clicks?, keep_awake?, performance_on_battery?,
  upscale?, overlay?: b, render_scale?: 0.5 | 0.67 | 0.77}` → `{}` once settings.toml has them
  and the state shows them. At least one key; anything else is `bad_request`. Acting.
- Followers: no module is told anything and nothing is restored afterwards. `notify`, `clicks`
  and `power` follow this state and each reads its own flag; no `gamemode` state means every
  flag is false. `keep_awake` is this module's own: a logind idle inhibitor (`idle`, `block`)
  held while `on`, in a core that may act.
  - `notify`, while `holds_notifications`: a new note that isn't critical is kept in
    `notify.list` and neither toasted nor sounded, as under DND; but `notify {dnd, dnd_from}`,
    the DND file and the OSD pill don't change, toasts already up stay, and nothing is replayed
    when the flag drops.
  - `clicks`, while `mutes_clicks`: as while `session.locked`, the sound thread is stopped and
    the device freed; the chosen sounds are kept.
  - `power`, while `performance` and on battery: the power mode is `performance`, as the
    daemon's own change (not saved as power.json's `profile`, no OSD). When the flag drops the
    mode is what the power source asks for. A mode picked by hand on battery during the game
    (`power.mode`, Fn+F11, the saver's) is kept and remembered as usual, and isn't forced over
    again until the flag has dropped and risen. On the charger the flag changes nothing.
- `upscale`, `render_scale` and `overlay` are read by the `mars-game` script, which a game's
  Steam launch options run (`mars-game %command%`); core only keeps them.
- **As built (2026-11-19, launch options):** the state also has `steam`: `null` when there is no
  `$XDG_DATA_HOME/Steam`, else `{games: n, with_mars_game: n, ge_by_default: b?, busy: b}`. `games`: installed apps
  the launcher counts as games (not Proton, the runtimes, the redistributables); `with_mars_game`:
  those whose `LaunchOptions` have the word `mars-game` in every account's localconfig.vdf (no
  entry, or no file at all, counts as without); `ge_by_default`: GE-Proton is Steam's default
  Proton in `config/config.vdf` (`null` without GE-Proton or that file); `busy`: a
  `gamemode.launch_options` is running.
  Counted at start and on `gamemode.recount {}` → `{}` (not acting; the Settings page sends it
  when it opens).
  Command `gamemode.launch_options {on: b}` → `{games: n, changed: n}` (`changed`: files
  written), acting, timeout 60 s. `playing` "Close the game first" while a Steam game runs;
  `unavailable` without Steam; `busy` while one already runs. A running Steam is closed
  (`steam -shutdown`, waited for up to 30 s, else `steam_busy` and nothing changed) and started
  again afterwards (`steam -silent` in an app scope of its own). On: options with the word
  `mars-game` stay; else `mars-game ` goes before the first `%command%`; empty options become
  `mars-game %command%`; other options follow it (`mars-game %command% OLD`); a game with no
  block gets one. Off: `mars-game %command%` becomes `%command%`, and options that are then
  only `%command%` become empty. With GE-Proton installed, on also makes it Steam's default
  Proton and moves games set to a hand-installed `GE-Proton*` onto it; off removes that default
  (gamemode/CONTEXT.md). Each file is backed up once beside it (`*.vdf.mars-backup`)
  and replaced atomically. gamemode/CONTEXT.md has the why.

### 3.1f `fonts` (2026-11-19)
- Two choices that reach every app: the text font and the coding font (`kind` `"text"` or
  `"code"`). The catalog is the repo's `theme/fonts.toml` (found as the schemes are,
  theme/CONTEXT.md; watched, so an edit shows at once; an edit that doesn't parse keeps the
  catalog as it was). Fonts come from one pinned commit of `google/fonts` on
  raw.githubusercontent.com; the first font of each kind is the default and is installed by
  packages.txt, so it has no files.
- State `fonts.catalog {text: [{id, family, preview: url|null}], code: [...]}`, in the file's
  order, the default first. `preview` is the raw URL of the font's upright face (its first
  file); null for a font with no files.
- State `fonts {text: {id, family, file: path?}, code: {...}, busy: "text"|"code"?}`. `file` is
  the applied upright face in `~/.local/share/fonts/mars/<kind>/`; missing for a font installed
  system-wide (the default) or when the file isn't on disk. id `"file"` is a font picked from
  disk. `busy` is the kind being installed, missing when idle. Nothing chosen (no table in
  settings.toml) shows the catalog's default.
- settings.toml: `[fonts.text]` and `[fonts.code]`, keys `id` and `family` (both, else the
  default). Core writes them (and a tried choice's file too, while one is on); mars-theme reads
  `family` and renders every app's font configuration.
- Command `fonts.set {kind, id}` → `{}`, acting, timeout 5 min. Every file of the font is
  fetched into a hidden `.NAME.incoming` beside its place and checked (an sfnt header and a
  family from `fc-scan`), then settings.toml is written, then the files are moved in and every
  other file in that kind's folder is deleted (the default: all of them, and its table's keys
  removed), then `fc-cache --force` runs on `~/.local/share/fonts/mars`, then a theme apply runs
  (theme/CONTEXT.md); the state changes, then the answer comes. A failed fetch or check, or a
  settings.toml that can't be written, changes nothing. Changes run one at a time, in order.
  Errors: `bad_request` `kind: "text" or "code"`, `id: a font id from fonts.catalog`;
  `not_found` `no KIND font ID`; `unavailable` `Offline`; `failed` `Couldn't download FAMILY`,
  `FAMILY: FILE isn't a font file`, a settings.toml error, or an fc-cache or theme apply
  failure (after one of those last two the font is in place and the state shows it).
- Command `fonts.choose {kind}` → `{family}` or `{cancelled: true}`, acting, no timeout (the
  portal file chooser, `.ttf`/`.otf`, as `wallpaper.choose`). The picked file is copied in under
  its own name (the source may move) and checked as above, then installed as `fonts.set` does
  with id `"file"` and `fc-scan`'s family. Error: `failed` `NAME isn't a font file`.
- A dev core answers `denied` to both commands. fonts/CONTEXT.md has the why.

### 3.1g `camera` (2026-11-19)
- The Settings > Camera page's choices and the camera's live facts. The camera is
  `src/mars-camera`: core neither starts nor stops it (camera/CONTEXT.md).
- settings.toml `[camera]`: `preset` (a name; absent = `Natural`), `fps`, `[camera.values]`
  (integers), own presets `[camera.presets."NAME"]` (the values and `fps`), `order` (preset
  names as arranged; names missing from it follow, built-ins first in their own order, then
  own ones by name). Values missing read as neutral, out of range as clamped.
- `~/.config/mars/camera.conf`: `key = value` per line, every key of `values` then `fps`,
  written atomically after each command and at start when its text differs (never by a dev
  core). `mars-camera-stream` reads it live.
- State `camera {on: b, source: "intel"|"libcamera"|null, apps: [s], preview: b, switched_off: b, recording: b, preset: s|null,
  edited: b, values: {exposure, shadows, warmth, saturation, contrast, brightness, skin, denoise,
  sharpness: i}, fps: i, mirror: b, presets: [{name, own: b, values: {...}, fps: i}], ranges: {KEY: {min,
  max, neutral, step}}, fps_choices: [30, 24, 15], usage: {cpu: f, memory_mb: f, watts: f|null}|null}`.
  - `on`, `source`, `preview`, `switched_off` from `$XDG_RUNTIME_DIR/mars-camera/state` (the
    monitor's; no file is off). `source` is null while off. `switched_off`: the camera key
    (Fn+F11, `mars-toggle-camera`) has it off for every app, and `on` stays false.
  - `preset`: the chosen one while it exists, `edited` when the values or fps differ from it;
    else the first preset (arranged order) with exactly these values and fps (`edited` false);
    else null (`edited` true).
  - `presets`: built-ins and own ones in the arranged order.
  - `ranges`: exposure -3..3, shadows / warmth / sharpness -100..100, saturation 0..200 (neutral
    100), contrast 50..150 (100), brightness -50..50, skin / denoise 0..100; neutral 0 unless
    given; step 1.
  - `apps`: programs other than mars-camera's with the loopback (the lowest
    `/sys/devices/virtual/video4linux/video*`) open, named by a Hyprland window of the process or
    an ancestor (its desktop entry's name, else its class), else `comm`; deduplicated.
  - `usage`: while `on`, every 2 s: `cpu` the stream's % of one core (utime + stime), `memory_mb`
    its VmRSS, `watts` the package's (RAPL `intel-rapl:0`; null when unreadable). Null while off
    and until two samples of the same stream pid exist.
- Commands, each acting (a dev core answers `denied`), each `{}` once settings.toml and
  camera.conf are written and the state shows it:
  - `camera.set {values?: {KEY: n}, fps?: i, mirror?: b}`: numbers rounded and clamped to
    `ranges`; none of the keys, an unknown key, a non-number, a non-boolean mirror or an fps not
    in `fps_choices` is `bad_request`. `mirror` (settings.toml `camera.mirror`, camera.conf
    `mirror = 0|1`) is no preset's: presets neither set nor compare it. The chosen
    preset stays (so `edited` turns true). Fire-and-forget calls are latest-wins per set of keys.
  - `camera.preset {name}`: values and fps become the preset's, and it is the chosen one;
    `not_found`.
  - `camera.save {name}` (trimmed): an own preset from the current values and fps, replacing an
    own one of that name, and it becomes the chosen one. A built-in's name (any case) is
    `exists`; empty is `bad_request`.
  - `camera.forget {name}`: own only; a built-in is `bad_request`, else `not_found`. Its place in
    `order` goes too.
  - `camera.arrange {preset, before?}`: the preset's place among all; no `before`: last. An
    unknown preset or `before` is `not_found`.
- Capture (2026-11-21), for the Inbox's camera: the ui holds the camera on (the monitor's
  `want` socket, so `preview`) while its viewfinder shows and attaches the answered `path`
  (`inbox.send_file`). Both read the loopback (1920x1080, look and mirror applied), each acting
  (`denied` in a dev core). Files are in `$XDG_CACHE_HOME/mars/camera/`, named "Photo
  YYYY-MM-DD HH.MM.SS.jpg" / "Video ….mp4" (" 2", " 3" on a clash); files there older than a
  day are deleted before each capture.
  - `camera.snap {}` → `{path}`: the current frame as a JPEG.
  - `camera.record {on: true}` → `{}` once `recording` is true: a 720p H.264 + AAC MP4 (about
    20 MB a minute) with sound from the default microphone. While one runs: `busy`
    "a clip is already recording". Needs `preview` too: else `unavailable` "the viewfinder
    isn't open".
  - `camera.record {on: false, keep: true}` → `{path}` once finished; `{on: false, keep: false}`
    → `{}`, the file deleted. None running: `not_found` "no clip is recording". `on` or `keep`
    missing or not a boolean: `bad_request`.
  - A photo or a clip while `switched_off`: `unavailable` "the camera is switched off
    (Fn+F11)"; while not `on`: `unavailable` "the camera isn't on". The program failing:
    `failed` with gst's own words (its first element error, else its last stderr line); a photo
    with no frame in 5 s, or a clip not finished 10 s after the stop: `failed`.
  - A clip is dropped (stopped, file deleted, `recording` false) when the monitor's state stops
    saying `on` and `preview`, when it stops by itself, and when the module restarts. The
    running clip is not in `apps`.

### 3.1h `arrangement` (2026-11-19)
- Where the screens sit and how each is used: the core of Settings > Arrangement (replaces
  nwg-displays). arrangement/CONTEXT.md has the why.
- State `arrangement {things: [Thing], mirroring: b, trying: {left: i}?, choices: {lid:
  "keep"|"sleep", new_screen: "ask"|"extend"|"mirror", remember: b, quiet_while_mirroring:
  b}}`. `things`: every real connector with a screen on it, lit or off, always in the same
  order (the built-in screen first, then by connector), so a page may key tiles by index. Thing `{id, connector, name, label, detail, internal, use:
  "main"|"extend"|"mirror"|"off", x, y, width, height, sizes: [{scale, width, height}], size,
  best, resolutions: [{key, width, height}], resolution, rates: [n], rate, rotation, smooth:
  {capable, on, at_next_login}, colour: "vivid"|"true", depth: 8|10, hdr: {capable, on},
  profile?, workspaces: "any"|"1-5"|"6-10", backlight}`. `x, y` are logical, the lit
  unmirrored screens' top-left at 0,0; a mirror carries its main screen's `x, y`. `sizes`:
  at most 5 whole-pixel scales around `best`, largest text first. `resolutions`: the preferred
  first. `rates`: at the current resolution, highest first. `profile`: the ICC file's name.
  `trying` counts down each second from 10; it stays at 0 while going back fails and is
  tried again each second. `mirroring`: a screen is shown mirroring now (a mirror of the
  built-in panel under a shut lid is shown on its own, so it is false then). Defaults: keep,
  ask, true, true.
- Commands, all acting (a dev core answers `denied`), each `{}` after the new state is
  published:
  - `arrangement.place {id, x, y}`: the dropped screen stays; the others are moved to their
    nearest free place where they overlap or touch nothing; the origin moves. `bad_request`
    for a mirror or a screen that is off.
  - `arrangement.main {id}`: the old main becomes `extend`; a screen that was off or mirroring
    is lit right of the others first.
  - `arrangement.use {id, use}`: `mirror` mirrors the main screen; turning the main screen off
    or making it a mirror hands `main` to an extended screen, else to a mirror, else
    `last_screen` (so is `extend` on the only lit screen). Lighting puts the screen right of
    the others, bottoms level. `mirror` and `off` are tried.
  - `arrangement.set {id, size: i | resolution: s | rate: n | rotation: 0|90|180|270 | smooth:
    b | colour: s | depth: 8|10 | hdr: b | workspaces: s}`, exactly one key besides `id`.
    `resolution`, `rate`, `depth` and `hdr` are tried. A new resolution keeps the rate if
    offered, else the highest, and the scale if it still gives whole pixels, else the best.
    `hdr: true` needs `hdr.capable` and sets depth 10; depth 8 turns HDR off. A workspaces
    range has one owner: claiming it sets the other screen's to `any`.
  - `arrangement.profile {id, path?}`: an absolute path; none clears it.
    `arrangement.profile.choose {id}` → `{path}` (null when cancelled; no timeout): the portal's
    file chooser (`*.icc`, `*.icm`), then as `arrangement.profile`.
  - `arrangement.keep {}`, `arrangement.revert {}` (no trial: nothing to do). A trial also goes
    back at 0, when the settings module finds no Settings window, and at core start. Changes
    made while a trial waits join it.
  - `arrangement.choose {lid?, new_screen?, remember?, quiet_while_mirroring?}`, at least one.
  - `arrangement.answered {id, key}` is `notify.post`'s `answer_to` for the new-screen note
    (key `extend:ID` or `mirror:ID`).
  - Errors: `bad_request`, `unknown_thing`, `last_screen` (also: no screen would show a
    picture, the lid counted), `trying`, `failed` with Hyprland's answer to `eval` (8 s). After
    a failed or timed-out `eval` the state shows what Hyprland shows; when that isn't the saved
    layout, or the change was a tried one, a trial is on and goes back by itself.
  - `place`: `x` and `y` within 100000 of the origin, else `bad_request`.
- Files: `~/.config/mars/arrangement.toml` (one layout per set of connected screens, the
  choices, rules waiting for a connector), `~/.config/hypr/monitors.lua` rewritten after every
  saved change in nwg-displays' shape plus workspace rules, `<core dir>/arrangement-smooth`,
  and `$XDG_RUNTIME_DIR/mars-shell/arrangement-trying` (empty, present while a trial waits;
  for mars-clamshell). First run imports monitors.lua. A file that can't be read is never
  overwritten (arrangement.toml is kept as `.broken`).
- Applies through Hyprland's `eval` at start, after each command and when the connected
  screens or their ports change (monitor events, 1 s settle), sending only rules Hyprland
  doesn't already show. A known set gets its remembered layout; a new
  screen follows `new_screen` (`ask` extends and posts a note with Extend and Mirror). Under a
  shut lid the built-in panel is left to mars-clamshell.
- Followers: `notify` holds new notes, as for game mode's `holds_notifications` (3.1e), while
  `mirroring` and `choices.quiet_while_mirroring` are both true.
- Devices (2026-11-20): `devices: [Device]` beside `things`, every device mars-link (3.1j's
  service) has linked and that told it its display, with or without a way for input to reach
  it, sorted by id. Device `{id, name, label, route: "cable"|"bluetooth"|"", link:
  "cable"|"wifi_direct"|"wifi", x, y,
  width, height, beside, pointer: b, screen: Screen, face: {colours: [s], picture: s}?}`, and
  `Screen` (the one device screen record; also `link.pairing.asking.screen` and
  `link.devices[].screen`) `{width, height, rotation: 0|90|180|270, shape: {width_mm: n?,
  height_mm: n?, corners: [n, n, n, n]?, cutouts: [{x, y, w, h}], folds: [{x, y, w, h, line:
  "vertical"|"horizontal", state: "flat"|"half_opened"}]}}`: `id` is the device key (as
  `link`'s ids); `link` how the link itself runs now (the UI names it with `Format.linkName`); `width, height` its
  physical size at the px per mm of the screen at the root of its chain (else its own logical
  size), as it is turned now; `x, y` in the things' space (may be negative); `beside`
  `{kind: "screen"|"device", id}`, the lit screen or the placed device its place hangs on; `pointer` the "Share pointer and keyboard" switch (default on).
  `screen.width, height` are the device's logical size as it is held now (turned: swapped) and
  `rotation` how it is turned; everything in `shape` is in that same turned frame, so a drawing
  takes the record's aspect and needs no turning of its own. In `shape`, mm are null when unknown; corners (top-left, top-right, bottom-right, bottom-left)
  are fractions of the shorter side, null when unknown; cutouts and folds are fractions of
  the width and height. A device
  always touches a lit screen or another device with at least a fifth of the shorter edge
  shared and never overlaps a screen or another device; screens never move for it. It keeps its
  place (screen or device, side, offset along it) when what it hangs on moves or it turns; when
  that would overlap it sits at the nearest free spot meanwhile. A new device goes right of the
  rightmost thing in the main screen's row with nothing on its right, bottoms level.
  - `arrangement.place {id, x, y}` with a device's id: where it was dropped; it lands at the
    nearest spot beside a lit screen or another device that is free of screens and devices;
    the devices hanging from it are left out and move with it. Not tried.
  - `arrangement.device {id, pointer: b}`. `unknown_thing` when the id is no shown device.
  - `arrangement.display {id, on: b}`: the device becomes (or stops being) an extra screen,
    by mars-link. `unknown_thing` when the id is no shown device; mars-link's refusal comes back
    as `failed` with its words. Not remembered. While `display.state` is not "off", mars-link
    ignores `pointer` for that device.
  - Saved in arrangement.toml as `[devices."KEY"] {name, beside | beside_device, side, along,
    pointer}`, for
    every set of screens. Core sends mars-link `PlacePointers` with every shown device whose
    `pointer` is on, after each change and to each new owner of `org.mars.Link`; a dev core
    never does.

### 3.1i `windows` (2026-11-20)
- How windows behave, kept in settings.toml's `[windows]`: `spacing` ("none", "compact" or
  "roomy"; absent or anything else is "compact"), `focus_follows_pointer` and `press` (both true
  when absent). `press` is the mars-press Hyprland plugin's dent where a window is clicked or
  tapped (src/mars-press).
- State `windows {press: {on: b, installed: b}, focus_follows_pointer: b, spacing: {choice: s,
  inner: n?, outer: n?}}`. `installed`: Hyprland has the plugin's `plugin:mars_press:enabled`
  option; `inner`/`outer`: Hyprland's `general:gaps_in`/`gaps_out` in px (null when it can't be
  asked). Both are asked each time the state is published.
- Command `windows.set {press?: b, focus_follows_pointer?: b, spacing?: s}` → `{}` once
  settings.toml has them and Hyprland has run `hypr/.config/hypr/window-choices.lua` again
  (`eval dofile`). At least one key; anything else is `bad_request`. A refused `eval` is
  `failed` with Hyprland's answer, the file already written. Acting. The pixel sizes of each
  spacing live only in that Lua file, which also runs at every config load, so a reload or
  login keeps the choices.

### 3.1j `link` (2026-11-20)
- Every topic that shows a device (`link`, `link.devices`, the pairing's `asking`) uses snake_case
  fields, `key` for its identifier and `link` (""|"cable"|"wifi"|"wifi_direct") for how it is
  reached; the wording of a link is the UI's.
- Phones and tablets paired with mars-link (`src/mars-link`, session bus `org.mars.Link`): the
  core of Settings > Phones & Tablets. link/CONTEXT.md has the service's facts.
- State `link {present: b, devices: [{key, name, link: ""|"cable"|"wifi"|"wifi_direct", look:
  ""|"looking"|"not_found"}], pairing:
  {rows: [s], closes_at, asking: {name, model, screen: Screen?, answered: b}?, ended:
  ""|"paired"|"declined"|"expired"|"failed"}?, setup: {state, closed, detail, ssid, password,
  rows: [s], phones, sent, total, downloads, closes_at}?}`. `present`: the service has an owner
  on the bus; while false `devices` is empty and `pairing` and `setup` null. `key` is the device's key (never
  shown); `name` is "Unnamed device" when the device gave none; `link` is how it is linked now
  ("" when not nearby; the UI words it, `Format.linkName`). Devices come newest pair first (the
  service lists them in the order they were paired). `look` is a look asked for with
  `link.look`: "looking" from the command until the device is linked or `LOOK_LIMIT` (20 s)
  after mars-link took the call, then "not_found" until the device is linked or another look
  for it starts; "" otherwise, and always "" on a linked device. Kept in core's memory only.
  `pairing` is null unless
  this core opened one: `rows` is the QR code's modules (`#` dark, one string per row, no
  margin), empty while the service is still making the code; `closes_at` is when the code
  stops working (unix seconds, from the service; 0 when it can't say or once ended);
  `asking` is the device that scanned it and waits for an answer: `model` as the device
  gave it ("" from an app that predates it), `screen` 3.1h's Screen record (null when the
  device told none: draw the fallback phone shape),
  `answered` once Pair was pressed (until the service answers). `ended` says why a pairing
  this core opened is over; it stays shown (rows and asking kept) until `link.cancel` or
  `link.pair`: "paired"; "declined" (`link.answer` false); "expired" (the window ran out with
  nobody asking); "failed" (the device left before an answer, or was gone by the time Pair
  was pressed). Re-read on `DevicesChanged` and whenever the service (re)appears.
- `setup` is the service's setup network (a phone without the app joins it and installs the app
  from the page that opens; null until first read). `state` "off", "starting" (the network is
  coming up; `detail` has the helper's words, such as "Waiting for Wi-Fi to connect") or "on";
  `closed` is why the last one ended: "" (none yet), "paired", "timeout" (10 minutes), "stopped"
  or "failed" (`detail` says why). `ssid` and `password` are the network's, fresh each time;
  `rows` is its Wi-Fi QR code (the same form as the pairing's, empty while off or being made).
  `phones`: devices on it now; `sent`/`total`: bytes of the latest app download and the app's
  size; `downloads`: finished downloads; `closes_at`: unix seconds it closes by itself (0 when
  off). Shown whoever started it; follows the service's `SetupChanged` (at most 4 a second).
- Commands; all but `link.cancel` and `link.setup_stop` are acting (a dev core answers
  `denied`), and answer `unavailable` while `present` is false. Each `{}` after the state shows the result.
  - `link.pair {}`: opens pairing (the service's `StartPairing`, at once) and answers once
    `rows` are in the state; `{}` at once when a pairing is already open. `failed` with the
    service's words, or "Couldn't make the QR code" (the pairing is closed again). The rows are
    redrawn when the service's code changes (its Wi-Fi group came up a few seconds later, so the
    code now carries the group's address).
  - `link.answer {accept: b}`: the service's `AnswerPairing`; `not_found` when no device waits
    unanswered. `{}` once `pairing.ended` shows the outcome.
  - `link.cancel {}`: closes the pairing this core opened (`pairing` null), also one whose code
    is still being made or one that ended, and the setup network this core opened; nothing
    when none is open. `link.pair` on an ended pairing opens a new code.
  - `link.setup {}`: opens the setup network (the service's `StartSetup`) and, unless one is
    open already, a pairing beside it: the page on the phone links to that pairing's code, and
    the device that pairs from it shows up as `pairing.asking` like any other. Answers once
    `pairing.rows` are in the state; `setup` follows as the network comes up. `failed` with
    the service's words: "the app isn't available on this laptop" (no APK in
    `~/.local/share/mars/link`), "the hotspot is on; turn it off to set up a phone",
    "setting up a phone needs this laptop's Wi-Fi". The service keeps the pairing open while
    setup runs (a new code arrives as a redraw, not an end) and closes setup once a new device
    is paired.
  - `link.setup_stop {}`: closes the setup network, whoever opened it; not acting (like
    `link.cancel`). The pairing stays open.
  - `link.forget {key}`: unpairs; the reply follows the re-read list. `not_found` for a key not
    in `devices`.
  - `link.ping {key}`: sends the device a ping (it shows a notification); `failed` "NAME isn't
    connected" when it can't be reached.
  - `link.look {key}`: looks for the paired devices out of reach now (the service's
    `LookNow()`, which skips the announce and direct-group backoffs for every unlinked device),
    and shows `look` "looking" on the device named. `{}` once the service took the call;
    `failed` with its words (the look is dropped again), `not_found` for a key not in
    `devices`.

### 3.1k `link.bar`, `link.devices`, `drag` (2026-11-22)
- The Devices bar icon, its panel and the drop shelf (link/CONTEXT.md, "Devices").
- State `link.bar`: null while no device is linked (the icon and its QML don't exist). Else
  `{glyph: "phone"|"tablet"|"devices", tooltip, progress, finished}`: `glyph` is the one linked
  device's kind (tablet when its `screen`'s short side is ≥ 600 logical px), "devices" for
  several; `tooltip` their names, ", "-joined; `progress` 0..1 over
  the running transfers' bytes, -1 when none runs; `finished` counts transfers that ended done
  since core started (the icon pops when it grows).
- State `link.devices`, built only while `ui.shown` has `devices` (panel) or `devices.shelf`
  (shelf); either keeps it live. On becoming shown it asks every device for fresh info.
  `{devices: [{key, name, link: ""|"cable"|"wifi"|"wifi_direct", look: ""|"looking"|"not_found"
  (as in `link`), reachable: b, seen: unix s?,
  screen: Screen?, battery: i?, charging: b, low: b, critical: b, seconds: i? (to full while
  charging), storage_free: i?, storage_total: i?, model, android, temperature: f?, hot: b,
  playing: {title, artist, playing: b}?, face: {colours: [s], picture: s}?, extend: {able: b,
  on: b, state: "off"|"starting"|"on"|"paused"}, sound: b, webcam: b, microphone: b, pointer: b,
  blocked: {sound: s?, webcam: s?, microphone: s?, pointer: s?, extend: s?}, used: unix s?}],
  transfers: [{id: i, key, device, sending: b,
  state: "sending"|"receiving"|"done"|"canceled"|"refused"|"failed", done, total (bytes),
  sized: b, name, detail, path: s?, ended: ts?}]}`. Devices: the linked ones (`reachable` true), last used first
  (`used`: last send or transfer, memory only), then the paired ones out of reach, last seen
  first: those have `link` "", every info field null (as never told), and no `extend`, `sound`,
  `webcam`, `microphone`, `pointer`, `blocked` or `used`. `seen`: unix seconds the device was
  last linked or unlinked (mars-link keeps it across restarts; null when never). `temperature`:
  the battery's, °C, one decimal; `hot` from 40 °C (`util::charge::HOT_AT_CELSIUS`).
  `pointer`: the pointer may cross to this device (`PointerSharing`). `blocked`: per control,
  null when it can be used, else why not: `"app"` (the device's Mars Link is too old to do it;
  for `extend` also a device that never told its screen), `"route"` (pointer only: neither a
  cable nor Bluetooth carries input to it, `arrangement`'s `pointer_able` false). The ui words every code, naming the
  device. `extend.able` is `blocked.extend == null`. `screen`, `face` and `extend.state` come
  from `arrangement`, `screen` and `face` copied as they are (null screen and face / off extend
  for a device that never told its screen). `?` fields are null until the device tells them. Transfers newest first, finished
  ones kept until `link.clear_transfers`; `name` is the file ("a.jpg and 2 more"), "" while a
  received one is running; `detail` is the second line without its size or time: "To Tab",
  "From Tab" while running, "" once done, "Cancelled", "Tab said no", "Failed · <why>"; when
  `sized` the ui appends the size (`Format.bytes(total)` once done, else
  `Format.bytesOf(done, total)`), then `ended` (`Format.recent`). `ended`: when core first saw
  the row finished, null while it runs. `path`: where a received `done` file (or folder) was
  saved, null for every other row.
- State `drag {active: b, sendable: b, what: "files"|"url"|"text"|null, image: b, x: f?, y: f?}`
  (hypr module, from the mars-drag plugin; nothing happens between drags). `x, y`: the pointer
  in the global layout's logical px from `marsdrag>>move` (null until the first move of this
  drag; moves only count while active, at most one publish per batch of events). The end sets
  only `active` false.
- Commands; all acting but `link.clear_transfers`, `unavailable` while mars-link has no owner,
  `not_found` for a key that isn't a paired device:
  - `link.send {key, urls?: [s], text?: s}`: file:// URLs go in one `SendFiles`; an https URL
    while `drag.image` is true is downloaded (50 MB cap) and sent as a file; other http(s) URLs
    go to `OpenUrl`; `text` to `SendText`. Neither urls nor text: the portal file chooser
    (several files) and `SendFiles` of the pick; `{}` when cancelled. `bad_request` when nothing
    in it can be sent; `failed` "NAME isn't connected" or the service's words. No timeout.
  - `link.extend {key, on}` (`SetDisplay`), `link.sound {key, on}` (`SetSpeaker`),
    `link.webcam {key, on}` (`SetCameraSource(key or "", "")`), `link.microphone {key, on}`
    (`SetMicrophoneSource(key or "")`), `link.pointer {key, on}` (`SetPointerSharing`, per
    device; was `{on}` for every device).
  - `link.cancel_transfer {id}`: `CancelTransfer`; `not_found` unless it is running.
  - `link.clear_transfers {}`: drops finished rows.
  - `link.reveal {id, token?}`: opens the folder of a received file (the folder itself when one was
    received); `not_found` for anything else.

### 3.1l `files` (2026-11-22)

Browsing files and folders, and the file picker's sessions. Everything here exists only
while followed: no watch, cache or reader runs while no picker (or later explorer) is open.
The MIME database (`/usr/share/mime/globs2`, `aliases`, `subclasses`, in `XDG_DATA_DIRS`
order) is loaded with the first followed topic or pick and dropped 30 s after the last one
ends. files/CONTEXT.md has the facts behind it.

Paths in topic names are one percent-encoded segment (`mars_core_proto::encode`).
`ORDER` is `name|modified|size|kind`, with `-desc` for descending; folders always first;
names compare case-insensitively with digit runs as numbers ("IMG_2" before "IMG_10").
`HIDDEN` is `shown|hidden` (whether dot files are listed). `FILTER` is `all`, or
`PICK.N` (filter N of pick PICK, 2.9 row id), or `folders`.

**A file row** (every list below):
```
{id: name, name, path, kind, mime, size: int|null, modified: ts, link: bool,
 broken: bool, matches: bool, image: bool, thumb: "/abs.png"|null, browsable: bool,
 textual: bool, where?: "~/Documents", special?: KEY}
```
- `id` is the name: unique within a folder. A rename is a remove and an insert. In
  `files.recent` and `files.search` rows `id` is the file's full path instead (names repeat
  across folders).
- `kind`: `folder image video audio pdf document spreadsheet slides text code archive other`
  (from the MIME type; the ui maps each to a glyph). `size` is null for folders.
- `special`: only on a folder that is one of the user's standard folders from
  `~/.config/user-dirs.dirs` (`desktop download templates publicshare documents music
  pictures videos projects`, the key lowercased, any other key as written), wherever the row
  appears (folder, recents, search). A key whose path is `$HOME` is disabled and never
  marked. The ui draws the matching folder glyph. In `files.folder` rows for `$HOME` sorted
  by plain `name` (ascending), the special folders come first, in name order; any other
  `ORDER` sorts as for every folder.
- `matches`: the file passes FILTER (folders always do; under `folders` only folders do).
  Rows that don't are dimmed and can't be chosen, never hidden.
- `image`: a JPEG, PNG, WebP, GIF or BMP under 64 MB: the ui may decode the file itself.
- `thumb`: a fresh thumbnail from the shared cache (`user_cache()/thumbnails/SIZE/`
  `md5(file URI).png`, newer than the file; SIZE tried in the order `large`, `x-large`,
  `xx-large`, `normal`), looked up for image, video and pdf kinds only.
  Core never writes thumbnails in v1.
- `browsable`: a regular file (not a link) whose type is a multi-file archive, so its path
  can be opened as a folder (`files.place` below). False inside archives.
- `textual`: the type is `text/*` or inherits from one (logs, configs, scripts, JSON, XML,
  CSV, source, any unknown `text/*`), and isn't an image, video, audio or PDF type. Said by
  name only; `files.details` checks the contents.
- Names that aren't valid UTF-8 are listed: `name` is the shown name (U+FFFD for each broken
  byte), `id` and `path` carry the exact bytes, and `image` is false (Qt opens files by text path).
- `where` only in recents and search rows: the parent folder, `~` for home.

**Topics**

- State family `files.places/MODE` (`MODE`: `open|save|folder`): `{sections: [{kind, title,
  places: [{id, name, path|null, glyph, removable: bool, home: bool}]}]}`. `kind` is
  `recent|places|pinned|devices`: the ui finds sections by `kind`; `title` is for display only.
  `home` is true only on the Home row. `glyph` is a word: `recent home
  desktop documents downloads music pictures videos templates public folder drive network
  phone`. Sections in order, each left out while empty except Pinned: recent (save and folder
  only: the 5 newest folders picks were answered in that still exist), places (Recents only for
  `open`; Home, then Desktop, Documents and Downloads from `user-dirs.dirs` when they exist and
  aren't Home; Music, Pictures, Videos and the others are reached by pinning), pinned (`~/.config/gtk-3.0/bookmarks`,
  `file://` lines only, in file order; label after the space, else the folder name; missing
  folders left out; always sent, empty or not), devices (mounted drives under
  `/run/media/$USER/` and gvfs mounts under `$XDG_RUNTIME_DIR/gvfs/`, named from the gvfs
  folder name: `smb-share:server=S,share=X` → "X on S", `mtp:host=H` → H with underscores as
  spaces). Read when the family opens; the bookmarks file and the two mount folders are
  watched while it is followed (a mount folder that doesn't exist yet is waited for through its
  nearest existing parent, as is a followed folder that is deleted or not made yet).
- State family `files.place/PATH`: `{path, name, crumbs: [{name, path}], exists, readable,
  writable, trash: "home"|"drive"|"none", free: int|null, total: int|null, live: bool, view: "list"|"grid"|"columns", loading, count,
  truncated: bool, error: null|"missing"|"denied"|"failed", archive}`. `crumbs` start at `~`
  for paths under home, else `/`. `view` is the remembered one (default list). `trash` says
  where a trashed file would go (files/CONTEXT.md). `free` and `total` are the bytes available
  to the user and the size of the file system holding PATH (`statvfs`), null when it can't be
  read; measured with each read of the folder and each coalesced change, never on a timer.
  `live` is false when the folder isn't watched: it is on a mount read by a helper (fuse,
  gvfs, network), or its watch was refused for another reason than not existing (the inotify
  watch limit used up, no permission); its rows stay as first read. A flip is republished.
- Archives browse as folders: PATH may continue below an archive file (`/a/b.zip/dir`; the
  archive is the first regular file on the path whose type is a multi-file archive). Then
  `archive` is `{path, format: string|null, writable: bool, loading: bool, fraction:
  float|null, encrypted: bool, skipped: int, error: null|"unreadable"|"encrypted"|"missing"}`
  (null outside archives; `archive.writable` true once read for zip, 7z and tar, plain or
  with gzip, bzip2, xz, zstd, lz4, lzip, lzma or compress), `writable`
  false, `trash` `none`, `free`/`total` null. Rows inside
  have the same shape (`link` true for symlink entries, `thumb` null). The index is read in a
  helper process when the first folder inside the archive is followed and dropped with the
  last (files/archive/CONTEXT.md); while it reads, `loading` is true with `fraction`, and
  the rows read so far are already listed (they grow as the read goes on; a folder not met
  yet has no rows until it is, and is `missing` only once the read is done).
- `files.unpack {path}` → `{path}`: copies one entry of an archive to a read-only file under
  `$XDG_RUNTIME_DIR/mars/files/archives/` (entries over 64 MiB, of unknown size, or that
  unpack past 64 MiB: `$XDG_CACHE_HOME/mars/files/archives/`; a dev or test core: its `--dir`), for opening in
  an app, previews and Quick Look. An encrypted entry waits on a `files.archive_password` prompt
  and answers once it opens (`encrypted` when the prompt is canceled or the archive closes);
  `bomb` when it unpacks to over 1000x the archive. Encrypted 7z needs the `7z` tool.
  `{path, preview: true}` (previews) refuses an entry past 64 MB with `too_big`, the same
  bound as `image` (not kept across a password prompt). A refused or failed unpack leaves no
  partial file, and the path answered is always a whole file. A path whose inner part has an
  empty, `.` or `..` part is `not_found`.
- List family `files.folder/ORDER/HIDDEN/FILTER/PATH`: the folder's rows, sorted. One
  snapshot, then list diffs from inotify (`dir_changes()` plus `ATTRIB`), coalesced for
  150 ms. Listing runs in `spawn_blocking`; folders past 2,000 entries publish the first sorted
  snapshot when the read is done, with `loading` true in `files.place` until then. One read
  runs per folder at a time: changes during it wait and are read when it lands. At most
  100,000 rows (`truncated`). A watch exists per PATH while any of the two families on it is
  followed, so the columns view watches each visible column and nothing else. Folders on
  `fuse.*`, gvfs and network mounts are read by a helper process instead and get no watch
  (their rows refresh on the next follow); one silent for 2 s answers `error: "failed"`.
- List family `files.recent/FILTER`: the 60 newest files (not folders) in the user dirs
  (Desktop, Downloads, Documents, Pictures, Videos, Music, top level) and one level below
  Pictures and Videos (Screenshots, Recordings…), newest first; extra field `fresh: bool` on
  at most the first 6 rows that match and are under 24 h old (the "Just now" strip). Read once
  per follow, not watched. Also the newest files on each mounted drive and gvfs mount from
  `files.places` (its top level and one level below, 200 entries per folder read at most):
  local folders first in the snapshot; each device's rows join as list diffs when its scan
  ends, with a 3 s limit per device. A scan that hit the limit ends the list with a row
  `{id: "", partial: true}`. Device scans run concurrently in `spawn_blocking` and are dropped
  with the follow.
- List family `files.search/FILTER/PATH/QUERY` (PATH is the folder to search, one encoded
  segment as in `files.folder`): up to 200 rows, folders first then by modified. When PATH is
  under home and in no hidden folder, and the file index (`org.freedesktop.LocalSearch3`,
  `/org/freedesktop/Tracker3/Endpoint`, `Query` with an fts match on the file name, results
  through the fd the call takes) already has an owner on the bus, the rows come from the index,
  limited to PATH (core never starts the indexer). Otherwise (devices, network shares, hidden
  folders, no index) the walk: PATH's tree breadth first, on PATH's mount only (no folder
  another file system is mounted on: drives, network shares, `/proc`), no
  symlinked folders followed, no hidden folders unless hidden files are shown, stopping at
  20,000 entries read or 2 s; rows join as list diffs while it walks, and a last `{id: "",
  capped: true}` row says the walk stopped early. The walk stops when the topic is dropped.
  QUERY is trimmed by the ui; a new query is a new topic (the ui waits 150 ms after the last
  key).

**Commands** (rows marked *acts* answer `denied` in observe mode)

- `files.pick {mode: open|save|folder|save_many, app: {id?, name?, icon?}, key?, pick?: s,
  title, accept?, multiple?, filters?: [{name, patterns: [{glob}|{mime}]}], filter?: i,
  folder?, name?, file?, names?: [s], choices?: [[id, label, [[id, label]], default]]}` →
  `{paths: [s], filter: i|null, choices: [[id, value]]}`; `canceled` when cancelled; bad args
  `bad_request`. `app` with a `name` is shown as given;
  else the name and icon come from `id`'s desktop entry (no `id`: the class of `hypr.active`),
  else the id, else "An app". `accept` loses its mnemonic underscores (`__` is a literal
  `_`); the prompt row's `accept` is always set, defaulting to Open / Save / Select by mode;
  `unavailable` when no ui came. Never times out. Not acting: it opens a window and changes
  nothing. `pick` is a token the caller chooses, unique among open picks (the portal sends its
  Request handle; in-shell callers leave it out). `choices` (the portal's a(ssa(ss)s); no
  options is a check, valued `"true"`/`"false"`) answer as `[[id, value]]`: one pair per given
  choice in its order, the ui's value when the answer carries one the choice takes, else the
  initial value (the given default when it is one of the options, else the first option, or
  `"false"` for a check). Ids it didn't give are dropped. The portal keeps at most 16
  choices of 64 options each, labels cut at 200 characters, and drops a choice or option with an
  empty id or an id already given. `save_many`'s
  `paths` are the chosen folder joined with each of `names`; an empty `names` or a name with
  a `problem` (`/`, NUL, `.`, `..`, too long) is `bad_request` before any prompt. The first folder shown: `file`'s
  folder, `folder`, the app's remembered folder, Downloads (open) / Documents (save), Home.
  When no ui is there (`ui.shown`'s ui flag false) for 10 s, every waiting pick answers
  `unavailable`.
- `files.pick_cancel {pick}` → `{}`: ends the pick that named that token, which answers
  `canceled` (the portal's Request.Close). Unknown token: `{}` (it already ended).
- `files.check_name {folder, name, original?}` → `{exists, is_folder, problem:
  null|"empty"|"slash"|"dot"|"too_long", extension: null|{was, now}, writable}`. `extension` is
  set when `name`'s extension differs from `original`'s ("" for none; a compressed tar's is the
  pair, `tar.gz`); the ui words it. `exists` is lstat (a dangling link exists); `is_folder`
  follows a link; `writable`: `folder` is a folder this user can make files in.
- `files.resolve {text, under?}` (the path box: `~/…` or `/…`) → `{folder: path|null, rest, target:
  path|null, target_is_folder, folders: [{name, path}]}`: the deepest existing folder, the
  unmatched rest, an exact case-insensitive match for the whole text, and up to 6 folders in `folder` starting
  with `rest` (case-insensitive, hidden ones only when `rest` starts with a dot). `text` is
  what the user typed or sees: a part holding U+FFFD stands for the one entry shown that way (a
  name that isn't UTF-8). A shown or case-insensitive name two entries share picks neither: the
  answer stops at the folder holding them (`target` null) and suggests both. `under` (an exact
  path, e.g. a picked suggestion) makes `text` relative to it, so a pick is never re-read from
  its shown form. Only a first part that is exactly `~` means home (`~notes` is a name, so
  without `under` it is no path: `folder` null). `..` and `.` fold lexically (`..` never above
  `/`), so `folder` and `target` never hold them.
- `files.details {path}` → `{kind_text, mime, kind, textual: bool, size, modified, items:
  int|null, items_more: bool, width?, height?, animated?}`. `kind_text` is the `<comment>` of
  `/usr/share/mime/TYPE/SUB.xml` (no `xml:lang`). `items` counts a folder's entries up to
  10,000. `width`/`height` from a PNG or JPEG header; `animated` (images only) when a GIF,
  WebP or PNG header says it has frames. For a `textual` row and a file of no known type, the
  first 32 KiB are read: text (UTF-8, no NUL) keeps `textual` (an unknown type becomes
  `text/plain`); anything else is typed by its contents through shared-mime-info's `magic`
  (`mime`, `kind`, `kind_text` follow it, so a video named `.log` is `kind` video).
- `files.peek {path}` → `{text, more: bool}`: the first 4 KiB of a `textual` file or one of
  no known type, cut at a character boundary; reads only those bytes. `failed` for anything
  else and for contents that aren't text.
- `files.page {path}` → `{picture}`: a PNG of a PDF's first page, longest side 1024 px, made by
  `pdftoppm` (10 s limit) into `$XDG_CACHE_HOME/mars/files/pages/MD5(uri).png` and reused while
  newer than the PDF. A newer `files.page` from the same client ends an earlier one still
  being made (`canceled`, its `pdftoppm` killed). At most once an hour, when a page is asked,
  pages made over 30 days ago go and the folder keeps only its newest 256 MiB. `bad_request`
  for anything but a PDF.
- `files.mkdir {folder}` *acts* → `{path, name}`: "New folder", else "New folder 2", 3…
  (`mkdir` fails on an existing name; the next number is tried).
- `files.rename {path, name}` *acts* → `{path}`. `renameat2(RENAME_NOREPLACE)`; `exists`
  when the name is taken by another entry. The entry's own name answers `{path}` (`failed`
  if it is gone); a case-only change on a case-insensitive file system (vfat, exfat,
  casefold) goes through a hidden `.mars-rename-N` sibling and answers `{path}` (`failed`
  naming that hidden path if the entry can't be put back after a refused second step).
  `bad_request` for a `problem` as above; a file system without NOREPLACE (some FUSE mounts)
  answers `failed` "This place can't rename without risking another file" rather than racing
  a check.
- `files.rename`, `files.trash` and `files.delete` act on the entry a path names: a trailing
  `/` is dropped (a symlink is never followed), and a path ending in `..` or `/` alone is
  `bad_request`.
- `files.trash {paths}` *acts* → `{undo, count}`. Before anything moves, any refused path
  refuses the call, with `detail.refused` (indices into `paths` of every refused one) and a
  msg naming one file and why: `no_trash_here` when every refused path is on a place with no
  Trash (FUSE, network, gvfs, virtual, or a drive whose Trash this user isn't allowed to
  make, e.g. a root-owned top; the picker sends those to `fileops.trash` with its
  window and offers the ended row's `forever` token), else
  `no_trash` (inside a Trash, "it is already in the Trash"; holds the Trash; read-only
  drive; no mounted drive; the trash folder can't be made). On a failure part-way: `failed`
  with `detail.undo` for the ones already moved.
- `files.untrash {undo}` *acts* → `{paths}`; every item is tried, each restored only if its
  old path is free. The first problem is the error (`exists` naming a taken path, `failed`,
  or `not_found` when the trashed file was emptied or replaced), with `detail.paths` (put
  back) and `detail.undo` (a new token for the ones still in the Trash, or null). An unknown
  or expired token is `not_found`.
- `files.delete {paths}` *acts* → `{}`: for good; folders with their contents, never following
  symlinks (`std::fs::remove_dir_all`). The ui confirms first.
- `files.pin {path, label?}` / `files.unpin {path}` *acts* → `{}`.
- `files.view {path, view}` (fire-and-forget, latest per path), `files.order {order}`,
  `files.hidden {shown: bool}`: remembered choices.

**Prompt rows** (2.9): kind `files.pick`, fields: `mode, app: {name, icon}, title, accept,
multiple, filters: [{name}], filter, choices: [{id, label, options: [{id, label}], value}],
folder, name, names, order, hidden, width, height`. `choices` is `[]` when the caller gave none;
`value` is the initial value (above), `options` empty for a check.
`order` and `hidden` are the remembered choices, so the ui can name its first `files.folder`
topic. Answered with `prompt.answer {id, paths, filter?, choices?, folder, width, height,
replace?, name?}` (`paths` absolute; save: the folder, with `name` the typed name as plain
text, never %-decoded, that core joins to it; folder modes: the folder) or
`prompt.cancel {id, folder?, width?, height?}`. Core checks an answer before ending the pick
and, when it fails, the row stays and the code says why (`detail.path` is the path it is about;
the ui words each one, `msg` is for logs): `missing`, `is_folder` (open: a folder), `filtered`
(open: outside the chosen filter), `not_folder` (folder modes), `one_only` (several paths where
one is allowed), `read_only` (save: the folder takes no files), `name_problem` (`detail.problem`,
as `files.check_name`), `timeout`; a path that isn't absolute is `bad_request`. A save path that
already exists (save: the path; save_many: each joined `folder/name`) needs `replace: true` (the
ui sets it only after the user said Replace), else `exists` with `detail.names` (the taken
names, in `names` order); a save path that is a folder, or a link to one, is `folder_clash`
with `detail.names` either way. One pick shows at a time; later ones wait in the list.

**Events**: none.

### 3.1m `activity` (2026-11-23)

What runs and what it costs (Settings > Activity). Sampled once a second only while some
client follows `activity`; nothing runs otherwise. Which rows exist (and their processes) is
looked at again every 3 s and after each command. activity/CONTEXT.md has where each number
comes from.

- State `activity {summary, energy, groups}`:
  - `summary`: `cpu {model, cores, threads, percent}`, `memory {total_bytes, used_bytes}`
    (used = total - available), `gpu {name, busy_percent, memory_bytes}`, `npu {name}?`,
    `disk {model, total_bytes, used_bytes}` (the root filesystem), `battery {percent,
    health_percent, cycles, charging}?`, `screen {name, width, height, refresh_hz}?` (the
    built-in panel, else the first). `percent` and `busy_percent` are of the whole machine.
  - `energy`: the energy estimate's own object (`measured`, `total_w`, `package_w`, `rest_w`,
    `idle_w`, `hours_left`, `hours_to_full`, `meters`, `fit_error_w`; any `*_w` may be null).
    `hours_left` is set only while discharging, `hours_to_full` only while charging (to the
    charge limit when one is set); each is null otherwise. `meters` lists what this machine has
    (`package`, `battery`); `measured` says whether this tick had a reading.
  - `groups`: `[{id: "mars" | "apps" | "system", rows: [Row]}]`, rows unsorted.
- Row `{id, kind: "feature" | "core" | "shell" | "app" | "system", name, glyph, icon, page?,
  cpu_percent, memory_bytes, gpu_percent, gpu_memory_bytes, energy_w?, energy_level: "none" |
  "low" | "medium" | "high", energy_since_open_percent, state: "on" | "off" | "always",
  pending: "starting" | "stopping" | "quitting" | "restarting" | null, switchable,
  requires: [id], actions: ["quit" | "force_quit" | "restart"], counted_in: "core" | null,
  detail: s | null, children}`. `pending` is set from a command's start until its unit or app
  settles (running, or gone; at most 10 s; a restart shows 2 s). `counted_in: "core"`: a feature
  with no slice of its own (Focus boost), whose work is Mars core's. `detail`: a short status
  line from other topics core holds, else null: devices "1 phone connected" / "1 tablet
  connected" / "N devices connected" (null with none linked), vpn "Connected" / "Not
  connected", camera "In use" / "Not in use", dictation "Listening" / "Transcribing" (null
  otherwise), inbox "N accounts" ("1 account").
  CPU: mean of the last 3 s, exactly 0 on a tick with no work. GPU (also `summary.gpu`):
  read every 3 s, the mean over those 3 s, held between reads, 0 once a read finds no work.
  Memory: private memory (anon + kernel), not file cache, read every 3 s. Ids: a feature's catalog id, `core`, `shell`,
  `app/<name>`, `desktop`, `sound`, `portals`, `background`, `system/<unit>`.
- Child `{id, kind: "account" | "window" | "process", name, cpu_percent, memory_bytes,
  gpu_percent, gpu_memory_bytes, energy_w, state, pending, switchable, address?}`. A child's
  `energy_w` is its row's split by CPU and GPU time; null for windows (their work can't be told
  apart from the app's other windows).: a feature's accounts (`inbox/<name>`, running or
  off), an app's windows (`address`; no usage of their own) and its processes over 1% CPU or
  100 MB (`process/<pid>`; read every 3 s, CPU and GPU the mean over those 3 s).
- Commands, all acting:
  - `activity.feature {id, on: b, with_dependents?: b}` → `{off: [id], on: [id]}`, what was
    switched in order. `id` is a feature or `feature/instance`. Writes `[features] off` in
    settings.toml, then disables and stops (or enables and starts) the feature's units, stops
    its slice or runs its `start` commands, and idles its core modules. Turning on also turns on
    the features it requires. Turning off a feature others require is `required` with
    `detail.dependents` unless `with_dependents`; then those go off first. `bad_request` for a
    feature without a switch, `not_found` for one not in the catalog.
  - `activity.quit {id}` → `{closed: n}`: closes each window of the app through Hyprland.
  - `activity.force_quit {id}` → `{}`: SIGKILL to every process of the app's units.
  - `activity.close_window {address}` → `{}`.
  - `activity.restart {id}` → `{}`: restarts the row's units; only rows whose `actions` have
    `restart` (Sound, Portals), else `bad_request`.

### 3.1n `trash` (2026-11-23)

The Trash view: every trash the user has (home, and each connected drive's, including one left on a FUSE or network mount, which takes nothing new), as file rows.
Read only; restore, empty and delete forever are `fileops` jobs (`fileops.restore`,
`fileops.purge`, 3.1s). Nothing runs while no `trash.*` topic is followed. trash/CONTEXT.md has the
facts behind it.

**Topics**
- `trash.items/ORDER` *(list)*, `ORDER` as `files.folder` (`name|modified|size|kind`) plus
  `deleted`, each with `-desc`; the view uses `deleted-desc`. `deleted` orders by date with
  unknown dates first (last with `-desc`), ties by name; the other orders put folders first.
  Rows are 3.1l file rows (`matches` always true), with:
  ```
  {id: path, path: "<trash>/files/NAME", name: original name, original: path|null,
   original_folder: "~/Documents"|"/run/media/me/Stick/docs"|null, deleted: ts|null,
   drive: "Stick"|null, orphan: bool, trash: "<trash>", trash_name: NAME,
   device: int, inode: int, born: [seconds, nanoseconds]|null}
  ```
  `id`/`path` are the trashed file's real path (unique across trashes), so `files.details`,
  `files.peek`, `files.page` and `files.folder` (browsing into a trashed folder, read only)
  work on it. `name` is the original's last component (`NAME` may be `a.txt.2`). `orphan`: an
  entry with no readable info file (no `original`, no `deleted`). `original: null` also when
  the info file's path is unsafe (outside its drive). `trash`, `trash_name`, `device`,
  `inode`, `born` (birth time; null where the file system has none) are for restore and
  purge, passed back as they came. Items of a drive that is not connected are not listed.
- `trash.summary/all` *(state)*:
  `{count, empty: bool, trashes: [{top: path|null, path, count}], truncated: bool,
  unavailable: [top|null]}`. `top` is null for the home trash; `unavailable` lists tops whose
  read passed 2 s. `count` is the names in each trash's `files/`: with no `trash.items` topic
  open, only those names are read (no info files). Every name is listed: `id`, `path`,
  `original`, `trash` and `trash_name` are exact (INTERFACE "Paths"), `name` is shown.

No commands.

### 3.1o `handlers` (2026-11-23)

Which apps open a type, opening files with them, and the user's default per type. No topics:
every command reads the mimeapps.list files, the MIME database and `installed_apps()` fresh
(nothing watched, nothing kept). handlers/CONTEXT.md has the lookup order and its sources.

`app = {id, name, icon, terminal: b}`, `id` the desktop id (`org.gnome.TextEditor.desktop`).
Offered apps take files (`%f %F %u %U` in Exec) and are shown in this desktop (not NoDisplay,
OnlyShowIn/NotShowIn), except a NoDisplay app the user named as default or added one.

- `handlers.list {mime}` → `{mime, default: app|null, recommended: [app], related: [app]}`.
  `mime` is the type the answer is for: a type that would run (`.desktop` entries, scripts,
  executables) answers for its first text type (`application/x-desktop` → `text/plain`); one
  with no text type (an ELF executable) answers `default: null`. `related` are apps for its
  parent types (`text/x-python` → `text/plain`).
- `handlers.all {}` → `{apps: [app]}`: every offered app, by name, for "Other app…".
- `handlers.open {paths: [s], app?: id, token?, remember?: b}` *acts* → `{launched: [{app,
  count}]}`. Without `app` each path opens with its type's default (as `list` answers), grouped
  per app; types without one fail the whole call with `no_app`, `detail: {mimes: [s]}`.
  `remember` (only with `app`) puts the app first in `[Added Associations]` for the paths'
  types. Starts it as `spawn.app {desktop_id: ID, files: PATHS}` does (core expands the field codes). `phone://` paths are
  `bad_request` for now; a missing path is `not_found`.
- `handlers.set_default {mime, app}` *acts* → `{}`. Writes `$XDG_CONFIG_HOME/mimeapps.list`
  (and a `{desktop}-mimeapps.list` there that sets the same type); system files are never
  touched. Unknown app → `not_found`; an app that takes no files → `bad_request`.
- `spawn.open {uri}` (3.0) asks the same lookup for one path or URI: a file's type, or
  `x-scheme-handler/SCHEME` for a link; the default it answers is the app that opens it.

### 3.1p `drives` (2026-11-23)

USB sticks, card readers, optical discs, internal data partitions (through UDisks2) and
connected network shares (gvfs). Nothing runs while no `drives.list/*` topic is followed.
drives/CONTEXT.md has the facts behind it. Until the picker moves over, `files.places` keeps
its own Devices section.

**`drives.list/all`** (list, the explorer's Devices section):
```
{id, name, kind: usb|card|optical|internal|network|phone, glyph: drive|card|disc|network|phone,
 path: s|null, mounted: bool, size: int|null, free: int|null, label, fs, removable: bool,
 locked: bool, can: {mount, unmount, eject, power_off}, busy: bool}
```
UDisks rows: `id` is the block device's name (`sdb1`); `name` is the label, else vendor and
model, else "N GB drive"; `path` is the first mount point; `free` comes from the file system
for mounted drives (null until known); `busy` is true while a free-space probe is stuck past
2 s. Locked LUKS partitions show with `locked` and every `can` false. System partitions
(root, `/boot`, swap, EFI, recovery) never show. Share rows: `id` is the gvfs mount name,
`path` its folder under `$XDG_RUNTIME_DIR/gvfs`, `can.unmount` means `drives.disconnect`;
`size` and `free` are null (nothing inside a share is touched to list it). Order: removable
and shares first by name, internal partitions last.

**Commands** (all *act*: `denied` in observe mode; each answers when UDisks2 or gio did):
- `drives.mount {id}` → `{path}`. An internal partition asks for admin through the polkit
  sheet; `denied` when refused.
- `drives.unmount {id}` → `{}`.
- `drives.eject {id}` → `{}`: unmounts every file system of that drive, locks its unlocked
  LUKS partitions, ejects and powers it off where the drive can. The first failure stops.
- Refusals for the three: `busy` (`detail.apps`: names of the user's programs using the
  drive), `locked`, `not_found`, `denied`, `unavailable` (no UDisks2), `failed` (UDisks2's
  message).
- `drives.connect {uri, user?, domain?, password?, anonymous?}` → `{path}`. Schemes `smb sftp
  ftp dav davs nfs afp`, else `bad_request`. `needs_login` with `detail {asks:
  user|domain|password, again: bool}` when the share asks for something not given (`again`:
  it was given and refused); the ui asks and calls again. `timeout` after 20 s. The password
  never reaches the log.
- `drives.disconnect {path}` → `{}`; `path` must be a share's folder (`bad_request`
  otherwise); `stalled` when even a forced unmount hangs.

**Events**: none.

### 3.1q `explorer` (2026-11-23)

One `mars-ui --app files` process (app id `dev.marsian.files`, lock `files.pid`, hello as
`ctl`) holds every explorer window; core starts it, adopts it after a restart, and it exits
when its last window closes.
- State `explorer {name, owned, running, ready, held}`: the FileManager1 bus name asked for
  and whether core owns it; whether the window process runs and has said it is ready; how
  many requests wait for it.
- `explorer.show {folders?: [loc], items?: [path], properties?: [path], token?}` → `{}`, not
  acting. `loc` is an absolute path, a `file://` URI or a place location (`trash:`,
  `phone://KEY/`); items and properties are paths or `file://` URIs. Anything else is dropped
  and logged. With nothing left, one window opens at the last folder used (else Home).
  Requests wait for `explorer.ready` while the window process runs; a process core started
  that ends before it is ready drops them (logged) and is not started again.
- `explorer.close_all {}` closes every window. From the window process: `explorer.ready
  {windows?}` once it follows `explorer.events` (`windows`: the prefix every window token of
  this process starts with, `files-PID-`, else `bad_request`; a new prefix sends
  `fileops.windows_gone` for the old one; core adopts the process by its lock file if it
  wasn't watching one), `explorer.leaving {offer?: {types: {mime: text}, image?: abs
  path, mark}}` as its last window closes (`offer`: the files offer it still owns on the
  clipboard; `mark`: 1-64 letters, digits or dashes, unique per offer, also offered as the
  type `application/x-mars-offer-MARK`). `explorer.pasting {job, types: {mime: text}}` → `{}`
  as soon as `fileops.move` answers a paste of a cut (the job and the clipboard types it
  pasted). `bad_request`: an empty `types`, a type that isn't one of `fileops.clip`'s five, a
  relative `image`, or a missing or malformed `mark`. `explorer.went {folder}` when a window
  shows a folder (core remembers it).
- An `offer` goes to the active ui as `ui.keep_files {types, image, mark}` on the `ui`
  channel: the resident shell offers the same types (and the picture's bytes) until another
  client takes the selection. It takes the selection only while it is empty or still carries
  the mark's type. An `image` on a mount that may stall (`fileops::mounts::stallable_top`, by
  the path's text), or that isn't a regular file (one check at a time, off the module task,
  2 s limit), goes as `""`, so only the file types are kept. Hand-overs are numbered as they
  arrive; one whose check ends after a newer one was sent is dropped.
- Core follows `fileops.jobs` while a `pasting` job runs. One that ends `done` with no
  problems sends `ui.drop_files {types}` (the shell stops keeping a copy whose every type
  has that text); one that fails, is canceled or is gone from the list is forgotten.
- Front door: `open explorer [LOC|URI]... [--select PATH...] [--token T]`, `toggle explorer`
  (raise, or a new window when none is open), `close explorer`. Relative paths are refused.
- D-Bus `org.freedesktop.FileManager1` at `/org/freedesktop/FileManager1` (dev/test cores:
  `org.mars.DevFileManager1`; a live core unless `[files] file_manager = false` in
  settings.toml, else no name and `name: ""`; `--allow explorer` keeps the dev name), asked for
  with `AllowReplacement | ReplaceExisting`, queued: a lost name comes back when the taker
  leaves, and `owned` follows it:
  `ShowFolders`, `ShowItems`, `ShowItemProperties` (`as uris, s startup_id`) → `folders`,
  `items`, `properties`, `token`.
  `smb://` and `sftp://` URIs map to their mounted gvfs folder; other non-`file` URIs are dropped.

**Events** on `explorer.events`: `explorer.show` (the request's fields, cleaned),
`explorer.raise {}`, `explorer.close_all {}`.

### 3.1r `props` (2026-11-23)

Properties window facts, a folder's size and permission changes. `files.details` stays the
source of kind text, MIME, item count and image size; this adds what it doesn't. props/CONTEXT.md.

- `props.details {paths: [abs]}` → `{details: [d]}` in order. `d = {path, owner: {uid, name|null},
  group: {gid, name|null}, mode: "0644" (4 octal digits, special bits included), kind:
  folder|file|link|other, access: {owner, group, other: LEVEL}, runnable: b (any execute bit),
  created: ms|null, accessed, modified, changed (ms),
  link_target: s|null, mount: {top, fs, read_only}|null, free: bytes|null (local mounts only),
  mine: b, groups: [{gid, name}]}`. A path that can't be read answers `{path, error:
  not_found|denied|failed, message}`. Answered within 3 s or `unavailable`.
- State `props.size/PATHS` (`PATHS` = absolute paths joined by NUL, one encoded segment): `{bytes,
  on_disk, files, folders, unreadable, other_mounts, done, stalled}` every 250 ms while walking
  and at the end. Hard links count once, links count as themselves, other mounts are not
  entered. Unfollowing stops the walk; a finished result is kept 30 s.
  LEVEL is `write` (read and write), `read`, `write_only` or `none`, from the read and write
  bits of that class.
- `props.permissions {paths, mode?: "0640" | set?: {who: owner|group|other|all, level: LEVEL} |
  runnable?: b, group?: gid}` *acts* → `{changed, skipped, failed}`: the named items themselves,
  changed at once. `set` gives that class the level's read and write bits (a folder also gets
  execute exactly where it reads; a file keeps its execute bits). `runnable: true` adds execute
  for the owner and for each class that reads, `false` takes every execute bit; `runnable` on a
  folder is `bad_request`. Only the user's own files (else `denied`); setuid/setgid/sticky in
  `mode` are `bad_request` and existing ones are kept; links are skipped; `group` must be one of the
  user's groups (else `denied`). When nothing changed and something failed the error is
  `failed` with the counts in `detail`. No undo token: the window sets the old bits back.
  `recursive` is `bad_request` here: a folder's contents change as a `fileops.permissions` job
  (3.1s), which has the undo.
- The window's rename is `files.rename` and its default app `handlers.set_default`; both
  already refuse in observe mode.

### 3.1s `fileops` (2026-11-23)

Copying, moving, duplicating, linking, trashing and deleting for the explorer, with progress,
pause and cancel. Its own module (own mailbox), so a long copy never waits behind a folder
read. The picker keeps `files.trash/delete/rename/mkdir`. fileops/CONTEXT.md has the safety
rules (temp names, NOREPLACE, EXCHANGE for replace) and the facts behind them.

*acts* rows answer `denied` in observe mode (dev profile). Job verbs reply at once with
`{job}`; the work shows in `fileops.jobs`. Paths are absolute and name entries (as in 3.1l:
`/a/b/` is `/a/b`; `.`/`..` endings are `bad_request`). `window` is an opaque token from
the ui, given back in the row.

**Topic** `fileops.jobs` (list, newest first):
```
{id, kind: copy|move|duplicate|link|trash|delete|undo|restore|purge|empty|permissions|extract|archive_edit,
 phase: queued|scanning|running|paused|asking|stalled|flushing|done|failed|canceled|interrupted,
 window: s|null, from: folder|null, into: folder|null, sources: [s] (first 3), source_count,
 current: name|null, items_done, items_total|null, bytes_done, bytes_total|null,
 fraction: 0..1|null, rate: bytes/s|null, eta: s|null, waits_for: job|null,
 ask: null|{kind: clashes, count, msg}, problems: [{path, code, msg}] (first 50),
 problems_more, left_in_both: [s], undo: token|null, forever: token|null, trashless,
 started: ts, ended: ts|null}
```
- `forever` and `trashless`: see `fileops.undo` (what couldn't go to the Trash).
- Totals are null until the scan ends. Counters change at most every 250 ms; a phase change
  shows at once. `rate` is a 3 s moving average; `eta` is null for the first 2 s of running
  and in every phase but `running`.
- `queued`: another job holds the same (source device, target device) pair (`waits_for`).
  Same-device moves are renames and never queue.
- `asking`: the scan found clashes (a name already in the target; folders merge, so only
  files inside them count), or names a FAT32/exFAT target can't hold. Nothing is written
  before the answer. `ask.msg` says which.

**Topic family** `fileops.clashes/JOB` (list; follow it while the clash sheet shows; empty
unless that job is `asking`), one row per clash, in scan order:
```
{id: n, reason: exists|bad_name, name: "Photos/2024/a.jpg" (relative to the source's folder),
 into_path: s|null, source: {path, kind: file|folder|link|special, size, modified (ms), mime, image},
 target: {path, kind, size, modified, mime, image}|null, newer: source|target|same|null,
 replaceable: b, proposed: s|null}
```
- `image` on each side is the same rule as the `image` of a listing row: a decodable type under 64 MiB.
- A folder meeting a folder is never a row: folders merge and their clashing files are rows.
- `replaceable` is false when a file meets a folder (or the reverse) and on `bad_name` rows.
- `bad_name`: the target is FAT32 or exFAT (by `statfs`) and the name holds `" * : < > ? \ |`,
  a control character, or ends in a dot or space. `proposed` swaps those characters for `_`
  and drops the trailing dots and spaces; `target` is null. A renamed folder never merges.
- `mime` is by name; thumbnails come from the `files` topics' `thumb` for `path`.
- `stalled`: running with no progress for 15 s (a dead mount); cancel stays offered. A job
  touching a `fuse.*`, gvfs or network mount runs in a helper process: cancel of a `stalled`
  one ends it at once (`canceled`, with a `failed` problem saying unfinished pieces stay).
  `flushing`: written, the removable/FUSE/network target is still taking it.
- Ended rows go 10 min after `ended`, unless they hold `problems` or `left_in_both`
  (then on `dismiss`).
- Problem codes: `denied`, `gone`, `special` (socket or device, skipped), `too_big` (also a
  file over 4 GiB bound for FAT32: refused before its first byte),
  `failed`, `metadata` (data copied, some details not kept), `kept_both` (the name was
  taken after the scan, even under a replace-all answer; also a replace cut off by a stop or
  one whose swap back failed: the msg names the other file's new name), `replaced_for_good`
  (a place with no Trash for the old file, `no_trash_here` below), `not_replaced` (a Replace
  whose old file the Trash refused, e.g. a file already inside a Trash, or whose
  drive couldn't be looked up: both were left as they were, nothing moved or restored; never
  `no_trash_here`, which offers Delete forever), `no_trash`,
  `no_trash_here` (a place with no Trash; the row's `forever` token can delete them),
  `unlisted` (an undo: a copied folder with no Trash whose contents weren't listed when it
  landed: over 20,000 entries or 8 MiB of them as encoded; it stays and gets no `forever` token),
  `changed` (a trash item's dev+inode differs from its row), `no_original` (a trash item
  without a known or safe original path), `linked` (a folder on a drive item's way back is a
  link that leads off the drive; the item stays in the Trash), `unavailable` (empty: a trash
  on a FUSE, network or read-only mount whose drive didn't answer in 2 s, left as it is),
  `no_space` and `read_only` (these two end the job `failed`).
- `left_in_both`: a cross-device move item whose source wasn't all removed: what had a
  problem, and what arrived or changed in it during the copy, stays there (a skipped clash
  stays too, named only when it sits inside a moved folder). Each item's files and folders
  are fsynced (one `syncfs` past 64 files or folders) before its source goes; a sync error
  keeps the source too.
- `undo`: set when the job ends having moved, copied, duplicated, linked, trashed or
  changed the modes of something (at most 100 000 mode changes; past that no undo); lasts 10 min (at most 20 at once, newest kept), forgotten on a core restart.
  Delete and undo jobs have none.
- `interrupted`: the core stopped while the job ran. Its half-written pieces are already
  removed; `problems` names each source that was cut off (`cut_off`), the job's record if
  that was cut off too, and a file whose replace on a place without EXCHANGE was cut off
  after its old one went to the Trash (`cut_off` on the target path; the msg says so). A
  file the job had set aside mid-replace (target) or mid-removal (a cross-device move's
  source) goes back under its name; if that name was taken since, `kept_both` (msg "moving
  or replacing", naming the other's new name); if its name may have been shortened, it
  comes back under the name it has with a `cut_off` on that path.
  `continue` (copy, move, duplicate, link, trash, delete, extract) or `discard`.
- Problem codes from undo: `changed` (edited, replaced or gone since, so left as it is),
  `exists` (the old name is taken now; nothing replaced).

**Topic** `fileops.summary` (state, the bar icon and the sidebar rings): `{active, asking,
fraction: 0..1|null, rate: bytes/s|null, eta: s|null, destinations: [{into, place:
path|null, fraction, asking}]}`. `active` counts jobs not ended (queued included);
`fraction` weighs jobs by bytes; `eta` is null while any job has no totals. `place` is the
sidebar place holding `into` (longest match over Home, user folders, pinned, devices), so
the ring goes on that row. Changes with the job rows; nothing ticks while nothing runs.

**Arriving rows** (`files.folder/*` rows, 3.1l): every row carries `arriving:
null|{job, fraction}`. While a copy (or a cross-device move) writes an item into a shown
folder, its half-written file or folder is listed under its final name (`size` = the item's
total) with `arriving` set, so the ui dims it and draws a bar; when it lands the same `id`
updates to `arriving: null`. A folder being merged into carries `arriving` too.

**Commands**
- `fileops.copy|move {sources, into, window?, on_clash?: ask|keep_both|skip|replace}`
  *acts* → `{job}`. `on_clash` answers the clash ask in advance.
- `fileops.duplicate {sources, window?}` *acts* → `{job}`: beside each source, named
  "NAME 2.ext", 3, ... (`.tar.gz` and similar stay whole).
- `fileops.link {sources, into, window?, on_clash?}` *acts* → `{job}`: symlinks to the
  absolute source paths.
- `fileops.trash {paths, window?}` *acts* → `{job}`: a path on a place with no Trash (FUSE,
  network, gvfs, virtual, or a drive whose Trash this user isn't allowed to make) is a
  `no_trash_here` problem; one inside a Trash, holding the
  Trash or on a read-only drive is a `no_trash` problem. Neither is ever deleted instead;
  each `no_trash_here` item's print (dev+inode+birth, size, times) is taken as it is refused
  and the ended row's `forever` token offers to delete them for good (see `fileops.undo`).
- `fileops.delete {paths, window?}` *acts* → `{job}`: for good, symlinks never followed. The
  ui confirms first.
- `fileops.restore {items: [{trash, trash_name, device, inode, born}], window?, on_clash?}` *acts*
  → `{job}`, kind `restore`: each item goes back to its `original` (the info file is read
  again when the job runs). A missing folder on the way is made again; a target on another
  device is copied, synced, then removed from the Trash. Clashes are the one `clashes` ask
  (folders merge). The info file goes only once its item has left the Trash, so a skipped or
  partly merged item stays listed. Items without an original are `no_original` problems; the
  ui offers "Restore to…" as `fileops.move`. A drive item whose way back leaves the drive (a
  link absolute or escaping its top, or a folder on another mount) is a `linked` problem and
  stays in the Trash; links that stay on the drive are followed.
- `fileops.purge {items: [...], window?}` *acts* → `{job}`, kind `purge`: those items
  removed for good (links never followed; the user's own read-only folders are made writable
  first), then their info files.
  `fileops.purge {all: true}` or `{trash: path}` *acts* → `{job}`, kind `empty`: every entry of
  every trash (or that one) and its info file, then info files left without an entry (not
  ones written in the last 10 s: another program may be trashing that item) and
  `directorysizes`. No undo; the ui confirms. Both refuse before a job exists:
  `bad_request` when `trash` isn't a trash this user has (home, or a connected drive's,
  a stray one on a FUSE or network mount included, found as 3.1n finds them) or a `trash_name` isn't one plain name; `not_found` when an item
  is gone or its dev, inode or birth time differ. At run time the same checks are made again per item
  (`gone`, `changed`).
- `fileops.new_folder {folder, name?, window?}` *acts* → `{path, undo}` ("New folder", 2, ...
  when no name). `fileops.new_file {folder, name, template?, window?}` *acts* → `{path, undo}`
  (`template` an absolute file to start from). Taken name → `exists`; no answer from a
  network or FUSE mount within 2 s → `unavailable` (the folder or file may still appear
  later; until that place answers, the next one there is `unavailable` at once). `undo` is a
  token (10 minutes, 20 newest) for `fileops.undo`: a folder goes only while empty and the
  same inode, a file goes to the Trash only while its size and times are unchanged; otherwise
  `changed` (or a Trash refusal, as for copies above).
- `fileops.extract {sources, into, on_clash?, window?}` *acts* → `{job}`, kind `extract`:
  `sources` are paths inside one archive folder (`/a/b.zip/dir/x`), or the archive itself
  for everything. `fileops.copy` with sources inside an archive becomes this job; `move` of
  them answers `read_only`. The entries are unpacked into a hidden
  `.NAME.mars-part-JOB` folder in `into`, then placed like a move: clash scan, one ask,
  NOREPLACE, folders merge. Everything from an archive whose top is not one folder lands in a
  folder named after the archive (`photos.zip` → `photos`, numbered when taken). Problems:
  `encrypted`, `bomb`, `unreadable`, `refused` (entries that would land outside, left out).
  Undo sends what was placed to the Trash.
- Edits inside an archive whose `archive.writable` is true are jobs of kind `archive_edit`
  (`into` the archive, `sources` the added items): `fileops.copy`/`move` with `into` inside an
  archive add the sources there (a move sends them to the Trash once the archive holds them),
  `fileops.trash`/`delete` of entries remove them, `fileops.rename {path, name, window?}`
  renames an entry (to its own name: a job that changes nothing, or problem `gone` when the
  entry isn't listed), `fileops.new_folder {folder}` inside one answers `{job, path}`. Clashes
  ask like a copy (`replace`, `keep_both`, `skip`). An encrypted archive uses the password it
  was unlocked with, else asks through a `files.archive_password` prompt; added entries are
  encrypted with it. Edits to one archive queued behind its running edit join one waiting job
  (same `job` answered) unless they touch the same names or differ in `on_clash`/`window`. The archive is rebuilt beside
  itself, exchanged in, and the old one goes to the Trash (removed where the place has no
  Trash: `replaced_for_good`); undo puts it back. If the Trash refuses it, the old archive is
  exchanged back and nothing moved in leaves its place (`not_replaced`). A move sends to the
  Trash only what went in: skipped or failed sources, files that arrived in a source
  folder during the rebuild, and files changed since they went in (`left_in_both`) stay. Archives on network or removable mounts answer `read_only`;
  other formats (rar, iso, deb, rpm, cpio, cab, tars with another compression) end with problem
  `read_only`. An entry whose stored name the tools can't match exactly (doubled slashes,
  names not stored as UTF-8), or a name the tool missed, ends with `failed` and no change. Problems: `gone`, `exists`, `changed`
  (the archive changed while it was rewritten; it is left as it was), `encrypted`,
  `unreadable`, `no_space`, `left_in_both`, `not_replaced`, `replaced_for_good`.
- `fileops.permissions {paths, recursive: {owner, group, other: LEVEL}, group?, window?}` *acts*
  → `{job}`, kind `permissions`: every file and folder below each path, then the path itself
  (children before their folder, so taking away a folder's own access can't stop the walk).
  Files get each class's LEVEL (3.1r) as their whole mode; a file that had any execute bit
  keeps running ("Allow running" rule: owner, and whoever reads), others get none. Folders get
  the same plus execute where they read. No special bits are set, existing ones are kept. Links and
  other mounts are passed; files that aren't the user's are `denied` problems, an entry swapped
  mid-walk is `changed`; `items_*` count entries, `bytes_*` stay 0. Refused before a job
  exists: a named path not the user's or a `group` not theirs (`denied`), a read-only mount
  (`read_only`), no `recursive` (`bad_request`: one item is `props.permissions`). No lane: it
  never queues. Not continued after a core restart.
- `fileops.answer {job, all: ANSWER}` or `{job, each: [[id, ANSWER]]}` *acts* → `{}`, only
  while `asking`; ANSWER is `replace|keep_both|skip`, the same words for both. `each` ticks
  every row of `fileops.clashes/JOB` once (`bad_request` otherwise). `replace` sends the old
  file to the Trash (deleted where there's none); a file meeting a folder can't be replaced
  and is kept both. On `bad_name` rows `skip` leaves the item out and the others use
  `proposed` (numbered if that name is taken).
- `fileops.pause|resume|cancel|start_now|dismiss {job}` → `{}`. Cancel removes the
  half-written item; finished items stay. `start_now` runs a queued job beside the one
  holding its lane. `dismiss` only on ended jobs.
- `fileops.windows_gone {prefix}` → `{}`: every window whose token starts with `prefix` is
  gone (the explorer module sends it when its process leaves or ends). A job tagged with one
  that is asking (clashes or a password) is canceled now; one not yet asking is canceled
  instead of asking later. Jobs that never ask run on. Empty `prefix` is `bad_request`.
- `fileops.retry {job}` *acts* → `{job}` (`{}` for an undo job): reruns an ended job that
  failed or holds problems under the same id; items already in place are skipped. It is
  checked again like a new job (`not_found`, `into_itself`, `read_only`, `unavailable`; on
  an error the row stays as it was), and the row's `undo` then covers both runs. While that
  check runs, a second `retry`/`continue` and `dismiss`/`discard` of the row → `bad_request`.
  Pieces an earlier run left (one that panicked or whose helper was killed) are removed
  first, with any problems on the row. An `interrupted` job → `bad_request` (use `continue`).
- `fileops.undo {undo?, window?}` *acts* → `{job}`: a new `undo` job. With `undo` it uses
  that token; with only `window` it uses the newest live token of jobs and new folders or
  files tagged with that window (`not_found` "There is nothing to undo" if none). A move goes back by
  rename (never over a taken name; across drives as a move job); copies, duplicates and
  links go to the Trash; trashed items come back; a file a Replace answer sent to the Trash
  is put back from it once the new one is out of the way (`exists` if its name is taken,
  it then stays in the Trash). Copies on a place with no Trash stay with a `no_trash_here`
  problem. What couldn't go to the Trash (these copies, and the `no_trash_here` items of a
  trash job) is kept apart from the job's `undo`: the ended row's `forever` token (and
  `trashless`, how many) is a separate plan; `fileops.undo {undo: forever, window}` deletes
  them for good, never following links: a trash job's item only while its print still
  matches, a copy only the entries it listed when it landed that are still as made; anything
  added or changed since stays as `changed`. It works once, within 10 min, and only with the
  `window` of the job that made it (no window, no token); Ctrl+Z (`window` only) never
  picks it. The ui asks first.
  Changed modes and groups are set back. Only items whose dev+inode still match
  are touched (copies also need the same size and times); the rest are `changed` problems.
  A used or expired token → `not_found`.
- `fileops.continue {job}` *acts* → `{job}`: reruns an `interrupted` job under the same id;
  sources that are gone are left out and names already in place are skipped. Other kinds
  (undo, restore, purge, empty, permissions, archive_edit) → `bad_request`, and so does a
  job whose pieces on a slow mount are still being removed (up to 10 s after start).
  `fileops.discard {job}` → `{}`: drops the row.
- `fileops.clip {paths, cut?}` → `{types: {MIME: text}}`: the clipboard offer for a file
  copy or cut, which the ui sets as one selection with every type. `x-special/gnome-copied-files`
  (`copy|cut`, then one `file://` URI per line), `text/uri-list` (CRLF lines),
  `application/x-kde-cutselection` `1` on a cut, `text/plain;charset=utf-8` (one path a line).
  Entries inside an archive are offered as `text/plain;charset=utf-8` only: other apps can't
  open those paths; pasting them in the explorer is a copy, which extracts.
- `fileops.clipped {types: {MIME: text}}` → `{paths, cut}`: what a paste brings, from the
  types the clipboard offers. Read in that order of preference: the copied-files list, the
  URI list with the cut flag, then plain text (`text/plain;charset=utf-8` or `text/plain`) only
  when every line is an absolute path or a `file://` URI; anything else is `{paths: []}`.
  `smb://` and `sftp://` URIs become their `$XDG_RUNTIME_DIR/gvfs` paths (as 3.1q matches them),
  else `not_mounted`; other hosts and schemes are `not_a_file`. Neither verb acts.

**Refusals before a job exists** (nothing touched): `bad_request` (relative or empty paths);
`not_found` (a source, or `into` isn't a folder); `into_itself` (`into` is a source folder or
inside one, by dev+inode up to `/`, so symlinks and bind mounts can't hide it); `read_only`
(read-only mount or no write access to `into`, or to a trashed/deleted path's folder);
`unavailable` (the checks on a network or FUSE mount took over 2 s).

**Events**: none.

### 3.1t `launch` (2026-11-23)

The apps that were started from a desktop entry and have no window yet, for the launch
placeholder. Nothing runs while the list is empty.

- List `launch`: empty when idle. Row `{id, desktop_id, name, started_at_ms, pid, mars,
  class_hint, icon_path, phase}`:
  - `id`: the launch's token (16 hex digits), the one the plugin is told and answers with.
  - `name`: the entry's `Name`. `started_at_ms`: Unix time. `pid`: the started process, null
    for an app started on the session bus (2026-11-24).
  - `mars`: our own window (desktop id or `StartupWMClass` under `dev.marsian.`, or a program
    named `mars-*`); it gets a card but never reaches `starting` and never gets a caption.
  - `class_hint`: `StartupWMClass`, else the desktop id without `.desktop`, lowercased.
  - `icon_path`: an absolute PNG (about 128 px) or SVG file, else null.
  - `phase`: `waiting`, then `starting` after 3 s (not `mars`), `gave_up` at 12 s, and the row
    goes 1.6 s after that.
- No row appears when the entry is unknown, or when a window of the app is open already (a class
  from the entry's `window_classes` matches a mapped client) and the launch is not an entry
  action named `new-…window` started through `spawn.app` (2026-11-24: launcher, `mars-app
  ID:ACTION`). A plain launch of an app that already has a row not yet `gave_up` joins that row
  (2026-11-24): the row keeps its `id` and card, takes the newer `pid` and scope, and its exit
  grace waits for every process it follows (a launcher's `mars-shell open settings` that hands
  off to the Settings window). A new-window launch always gets a row of its own.
- A row ends (is removed) when a window of the app opens (one window ends the oldest row it
  matches), when `hyprskeleton>>claimed,TOKEN,ADDR` arrives, or when the process has exited and
  no window came within 2 s (that one goes to `gave_up` first); at the exit itself a window
  already there ends it at once. A new-window row of an open app ignores the exit (the process
  hands the request to the running app and ends) and ends by a window or at 12 s.
- The plugin shows the card only if no window came within 150 ms (2026-11-24); a quicker window
  is `claimed` then `released` with no `reserved`, and ends the row the same way.
- `hyprskeleton>>cancelled,TOKEN` (the user closed the card with the close-window binding while
  it held focus) ends the row and stops the app: its scope is stopped (systemd `StopUnit`, mode
  `replace`), which ends every process in it, children included. Not stopped when a mapped
  window's process is in that scope; a scope already gone (the app handed off and exited) is
  just forgotten.
- Commands `launch.started`, `launch.exited`, `launch.window_opened`, `launch.claimed`,
  `launch.slot_released`, `launch.cancelled`, `launch.card_shown` are internal (core's own
  modules tell them; a client's call is `unknown`). `hypr` passes on `openwindow` and the
  `hyprskeleton>>reserved` (as `card_shown`), `claimed`, `released` and `cancelled` lines.
- Every launch comes from one place (2026-11-24): a new `.scope` unit in the user manager named
  as the XDG app-unit convention names one, `app-[LAUNCHER-]ID-RANDOM.scope` or
  `app-[LAUNCHER-]ID@RANDOM.scope` (ID systemd-escaped, RANDOM letters and digits), whose ID is
  an installed desktop entry, starts a launch once its start job is done: the scope's first
  process is its pid, the scope its unit (so a cancel stops it). Core's own scopes are named the
  same way and come through the same stream: `spawn.app`, `handlers.open`, `spawn.open` with a
  default app, `spawn.adopt`, the Settings window (`dev.marsian.settings.desktop`) and the
  explorer's window process (`mars-files.desktop`); so does a `spawn.cmd` as an app whose
  program is also an installed entry's id. Not followed by a dev core in observe mode.
- An entry with `DBusActivatable=true` that `spawn.app` (or `spawn.open`, `handlers.open`)
  starts on the session bus (3.0) is told by spawn itself (2026-11-24): no pid, no scope, so no
  exit is followed and a cancel only ends the row. A failed call ends its row at once.

**Events**: none.

### 3.2 `hypr`
- Owns: Hyprland `.socket.sock` requests and `.socket2.sock` events (several readers are allowed,
  so a dev core can read beside the live shell).
- Lists `hypr.monitors {id: connector, focused: b, x, y, width, height: i, transform: i,
  scale: f, logical_width, logical_height: i, active_ws: i}` (`width`/`height` are Hyprland's
  pixel mode; `logical_*` are the size in layout pixels, rotated and scaled, rounded as Hyprland
  does), `hypr.workspaces {id: s(num), num: i, name: s, monitor: s, windows: i}` (special
  workspaces without an id skipped), `hypr.clients` (subscribed only while needed: launcher, claude
  jump) `{id: address, class, initial_class, title, pid: i, workspace: s, focus_history: i,
  fullscreen: i, mapped: b}`. State `hypr.active {window: address?, class, title, fullscreen: i, pid: i?}`.
  Events coalesced per loop turn, as `coalesced()` does today.
- **As built:** `hypr.bar/CONNECTOR` (a family, 2.3), the bar's workspace slots on that output
  `{id: s(num), num, label, active: b, …}` as `BarPanel.read_workspaces` makes them (golden-tested).
  `hypr.clients` and the commands are not built yet (read-only module).
  **As built (acting, 2026-11-16):** `hypr.focus_window {address}` (`dispatch hl.dsp.focus({
  window = 'address:0x…' })`; an address that isn't `0x` + hex is `bad_request`),
  `hypr.focus_workspace {num}` (`… workspace = 'N' …`), `hypr.run_binding {keys}` (`eval
  mars_run_binding("KEYS")` 150 ms after the ask; the reply waits for it). Hyprland's answer
  other than `ok` is `failed` with its text. `--allow hypr`.
- Commands: `hypr.focus_workspace {num}`, `hypr.focus_window {address}`, `hypr.binds` -> rows with
  description (filtering as `launcher/shortcuts.py:75-91`), `hypr.run_binding {keys}` (via
  `hyprctl eval 'mars_run_binding("…")'`, 0.15 s after the launcher hid), `hypr.caret` ->
  `{active, x, y, w, h, why?}` (`j/marscaret` from the mars-caret plugin), `hypr.option {name}`,
  `hypr.set_opaque {pid, title, on}` (the Inbox window's `solid()`), `hypr.effect {…}` (requests to
  the effects plugin, fire-and-forget).
- Covers: bar workspaces, launcher windows, claude jump, emoji placement, inbox opacity, host.md 6.

### 3.3 `gesture`
- Owns: a thread with libinput (path backend) on the touchpad's `/dev/input/eventN` (`input` group),
  the replay of Hyprland 0.57's workspace-swipe rules (`bar/swipe.py` `Track`: 5-unit start,
  one-workspace cap, direction lock, cancel ratio, min speed), options read through `hypr`.
- Stream `gesture.swipe {phase: "begin"|"update"|"end", from: i, to: i?, progress: f?}`.
  The ui moves the pill with TRACK.
- Retries every 30 s without a touchpad; ignores swipes while `$XDG_RUNTIME_DIR/mars-touchpad-off`
  exists. Covers bar.md swipe items.
- **As built:** no `cancel` phase (the Python has none: a swipe that goes nowhere ends with
  `to: null`; `progress` is null on `end`). libinput is loaded with dlopen (`libinput.so.10`, no
  build-time dependency) on a thread of its own that sleeps in poll() at rest. Core does not
  re-read the workspaces 200 ms after `end`: `hypr` follows Hyprland's events. No mars process
  switches the workspace at a swipe's end: Hyprland's `hl.gesture({ fingers = 3, direction =
  "horizontal", action = "workspace" })` does (hypr/input.lua). The touchpad-off
  rule is new (the Python bar moved its pill while Hyprland ignored the touchpad). `Track` is
  golden-tested (`goldens/swipe.jsonl`); not yet seen with real fingers.

### 3.4 `notify`
- Owns: `org.freedesktop.Notifications` at `/org/freedesktop/Notifications` on the session bus
  (REPLACE + ALLOW_REPLACEMENT), the D-Bus activation file target (change:
  `SystemdService=mars-core.service`), its own session connection.
- Spec 1.2 as today: capabilities, `GetServerInformation ("mars-shell","marsian","1","1.2")`, ids
  from 1 wrapping at 0xFFFFFFFF, `replaces_id`, sync hints (`x-canonical-private-synchronous`,
  `synchronous`, `x-dunst-stack-tag`), `NotificationClosed` reasons 1/2/3, `ActionInvoked`,
  `ActivationToken`, the VIA separator (U+2063), one-time code detection, urgency timeouts
  (4000/6000/0 ms), `transient`, `resident`, history of 50, DND.
- Pictures: `image-data` / `image-path` / a file `app_icon` -> core writes a 160 px centred square
  PNG to `$XDG_RUNTIME_DIR/mars/notify/<id>-<n>.png` (today the ui scaled and cropped it the same
  way), off the loop.
- **Toast lifetime moves to core**, so it works with the ui closed and transient notes still close
  with reason 1: max 3, newest first, expiry timers, held while `notify.hold {on:true}` (pointer over
  the toasts), on release each gets max(1500 ms, half its remaining), no toasts while
  `notifications` is shown, DND keeps all but critical away, opening the center clears toasts.
- List `notify.list {id, app, group, icons: [s], picture: path?, summary, body (sanitised markup:
  b, i, u, a href kept; img removed; br and newlines to spaces), actions: [[key, label]] (first 3),
  default: b, urgency: 0|1|2, critical: b, code: s?, resident: b, ts}`.
  List `notify.toasts {id}` (ids into `notify.list`, plus transient notes that are not kept:
  those rows carry the full note). State `notify {dnd: b, server: "owned"|"lost"|"starting",
  dnd_from}` (`dnd_from`: the last `notify.dnd`'s `from`, "" for a key or the front door,
  "saved" as read back at start).
- Commands: `notify.dismiss {id}` (reason 2), `notify.dismiss_latest`, `notify.dismiss_all`,
  `notify.clear`, `notify.clear_group {group}`, `notify.dnd {on?|toggle, from?}` (OSD pill
  when the center is not shown, as today; the center's button sends `from: "center"`), `notify.invoke {id, key, token?}` (emits `ActivationToken` when a
  token came, then `ActionInvoked`; dismisses unless resident; the ui creates the token because it
  needs a Wayland surface), `notify.copy_code {id}` (wl-copy + OSD "Copied CODE"), `notify.hold {on}`.
- Internal API for other modules (no bus round trip, and no deadlock on our own server):
  `post(app, summary, body, icon, urgency, key, actions) -> id`, `on_action(id, fn)`,
  `quiet(fn)` (claude's hook, with the 300 ms "maybe"). Replaces `notify-send` in the power and VPN
  daemons, setup, timers, Bluetooth errors, the doorbell.
- Stored: `~/.local/state/mars/notifications.json {"dnd": b}`. History not stored (parity; see
  question Q6).
- Covers: notifications.md all of Server, Parsing, Arrival, the toast rules; system.md 9.1.
- **As built (acting, 2026-11-16):** the real name is served by the live profile and by a dev or
  test core with `--allow notify`; otherwise `org.mars.DevNotifications`. Dismiss, clear, invoke,
  DND and copy_code act on the name served.
- **As built (2026-11-18):** `notify.post {app, summary, body, icon, urgency, key, transient,
  suppress_sound, actions: [[key, label]], answer_to}`: `answer_to` (a verb, from a module
  only) is told `{id, key}` when one of the note's actions is invoked.
- **As built (2026-11-21):** `notify.withdraw {key}` closes the live note posted under that
  key, as its app would; nothing under the key is not an error. `power` withdraws its
  low-battery warning when the charger goes in.

### 3.5 `polkit`
- Owns: `org.freedesktop.PolicyKit1.AuthenticationAgent` at `/dev/marsian/Shell/PolkitAgent` on its
  own system bus connection; registration for this session (retry every 30 s while another agent
  holds it, log once); re-register when polkitd restarts (today missing: an addition, noted).
- PAM: through `libpolkit-agent-1`'s `PolkitAgentSession` on a GLib thread (it knows polkit 128's
  socket-activated helper), or the helper socket directly (spike; Q4). Identities `unix-user` /
  `unix-group`, mine preferred; `program` from `command_line`, `program`, else the action id.
- Prompts kind `auth` (2.9). Wrong password: `error` + `failed` rises + a new conversation starts.
  Empty answers are refused by core too (faillock), not only by the ui. Failure replies
  `org.freedesktop.PolicyKit1.Error.Cancelled` "The authentication was dismissed".
- Commands: only `prompt.answer` / `prompt.cancel`. Covers polkit.md Agent and Request; system.md 9.2.
- Never run unattended (section 8).
- **As built (2026-11-16):** pure Rust, no libpolkit-agent and no GLib thread: core speaks the
  helper's line protocol over `/run/polkit/agent-helper.socket` (modules/polkit/CONTEXT.md).
  State topic `polkit {agent: "observing"|"registered"|"waiting", why}`. Prompt phases
  `waiting`, `starting`, `asking`, `checking`. Acts only where it may (`--allow polkit`).

### 3.6 `wifi`
- Owns: iwd object manager on the system bus; the iwd Agent at `/dev/marsian/shell/wifi_agent`
  (re-registered when iwd's name owner changes; `AlreadyExists` ignored); the SignalLevelAgent at
  `/dev/marsian/shell/bar_signal` with floors -60, -67, -74, -81; children `ip -j addr|route`,
  `resolvectl dns` (3 s each; netlink later if wanted); the captive portal probe
  `http://nmcheck.gnome.org/check_network_status.txt` (5 s, re-checked after 300 s).
- State `wifi {state: "loading"|"noiwd"|"nodevice"|"off"|"connecting"|"disconnecting"|
  "disconnected"|"connected"|"roaming"|"ap", powered: b, scanning: b, network: {id, name, bars: i,
  dbm: i?}?, joining: s?, portal: b?, subtitle: s, error: s?, bar: {glyph, tooltip}}`.
  List `wifi.networks` (subscribed while the panel shows) `{id: path, name, security: s,
  known: b, open: b, enterprise: b, bars: i, dbm: i?, joining: b, asking: b, error: s?, sub: s?,
  tooltip: s}`, in today's order (known first; strongest first; re-sorted only when the set of
  networks or the set with levels changes; joined one left out). List `wifi.saved` (**As built:**
  was `wifi.known`) `{id, name, hidden: b, auto: b, sub: s, kind: s, joined_at: ts?}` (`sub` has no age; the ui adds `Format.joined`). State `wifi.link` (subscribed on the details or main page; core
  polls every 2 s / 6 s as today, by the topic argument `wifi.link/details|main`) `{signal, band,
  speed, security, connected_for, ip4, ip6?, router, dns, bssid}` as display strings.
- Commands: `wifi.power {on}` (Adapter first, then Device), `wifi.scan`, `wifi.join {network}`,
  `wifi.join_hidden {name, password}`, `wifi.disconnect`, `wifi.forget {known}`,
  `wifi.autojoin {known, on}`, `wifi.wps {on}`, `wifi.signin {token?}` (forget the portal result, open
  `http://neverssl.com`). Error strings and per-row errors for 8 s as `wifi/actions.py:58-64`.
- Prompts `wifi.passphrase`; wrong password re-asks with "That password didn't work. Try again."
- Inside core it gives `vpn` the SSID (replacing `gdbus monitor` and `busctl`) and the launcher
  its Things. Covers wifi.md (not hotspot), bar Wi-Fi items, launcher Wi-Fi Things, system.md 9.3.
- **As built (portal):** `portal: true` in `wifi` is set by the probe above, run from the link
  poll (panel showing, joined), through media's curl `Http`; cleared on the online answer, an
  error, or leaving the network; `wifi.signin` makes the next poll ask again.
- **As built (read-only):** topics `wifi`, `wifi.networks`, `wifi.saved`, `wifi.link` (no page
  argument), `wifi.bar {kind, name, bars, hotspot, glyph, tooltip}` and `wifi.hotspot` (the
  hotspot's read side; its password stays out of every topic, 5.4). Core composes every text and
  glyph; rows carry their details-page fields (an addition to this section). No agent, no signal-level agent
  (the bar's bars stay at 4 while connected, as the Python's default), no scan. `vpn` reads the
  SSID from `wifi.bar` (kind `connected`).
- **As built (acting, 2026-11-16):** in a core that may act: `wifi.power {on}`, `wifi.scan`,
  `wifi.join {network}` → `{joined: b, error?}` once Connect ends (no timeout; a wrong password
  asks again under the same reply; row errors are not `failed`), `wifi.disconnect`, `wifi.forget
  {known}`, `wifi.autojoin {known, on}` (`{}` or `failed`, also `error` in `wifi` for 8 s). The
  agent at `/dev/marsian/shell/wifi_agent` (registered whenever iwd appears) puts up
  `wifi.passphrase {network, name, note}` only while `wifi` is shown. Rows `joining`, `asking`,
  `error` (8 s). Not built: `join_hidden`, `wps`, `signin`, the signal-level agent, `hotspot.*`.

### 3.7 `hotspot`
- Owns: `~/.config/mars/hotspot.json` (0600, atomic, re-read before every change, defaults on
  first use), watches of `/run/mars-hotspot/state.json` and the settings file,
  `systemctl start|stop --no-block mars-hotspot@USER.service`, `iw dev ap0 station dump` with
  `/run/mars-hotspot/leases`, reads `/var/lib/mars-hotspot/USER.json`, the doorbell (through
  `notify.post` with Allow/Block, sync key `mars-hotspot-MAC`, dismissed = not rung again), QR
  matrices through `qrencode -t ASCII` (cache of 8).
- State `hotspot {installed: b, state: "off"|"starting"|"stopping"|"on"|"waiting"|"error",
  subtitle: s, summary: s, error: s?, name, password, vpn: b, approve: b, pending: [{mac, name}],
  clients: [{mac, name, ip, down, up (bytes), tooltip, pass: b}], blocked: [mac], passes: [{id,
  password, used: b, device: s?, sub: s}]}`. Polling of clients only while the hotspot page is
  shown (2 s) or the main page (6 s), as today.
- Commands: `hotspot.power {on}` (8 s "Couldn't start"), `hotspot.set {name?, password?, vpn?,
  approve?}` (validation strings of `hotspot.check`), `hotspot.allow|block|unblock {mac}`,
  `hotspot.pass_new` -> `{id}`, `hotspot.pass_remove {id}`, `hotspot.random_password`,
  `util.qr {text}` -> `{rows: [s]}`.
- Root: unchanged (`/etc/mars/hotspot`, its unit, the polkit rule). Covers wifi.md hotspot sections
  and doorbell; system.md 9.8.
- **As built:** the `wifi` module owns it; the hub routes `hotspot.*` there. `wifi.hotspot` is the
  short form (no password) for the main page and the launcher. **As built (acting,
  2026-11-16):** topic `hotspot {state, running, subtitle, summary, error?, pending, clients,
  blocked, name?, password?, vpn?, approve?, passes?}` (the last five once the settings file
  exists); `hotspot.power {on}` answers once state.json agrees or after 8 s; `hotspot.set`,
  `allow|block|unblock {mac}`, `pass_new` -> `{id}`, `pass_remove {id}`, `random_password` ->
  `{password}`, `hotspot.qr {text}` -> `{rows}` (was `util.qr`). No doorbell (the Python bar's
  still rings), no QR cache, no `installed`.

### 3.8 `bluetooth`
- Owns: BlueZ object manager; `org.bluez.Agent1` at `/dev/marsian/shell/bluetooth_agent`, registered
  only during a pairing core started, answering only bluetoothd's name owner; discovery
  (`SetDiscoveryFilter {DuplicateData:false}` + `StartDiscovery`) while `bluetooth` is shown and the
  adapter is on.
- State `bluetooth {state: "loading"|"nobluez"|"on"|"off"|"blocked"|"turning-on"|"turning-off"|
  "unavailable", reason: s?, discovering: b, subtitle: s, error: s?, bar: {glyph, tooltip}}`.
  List `bluetooth.devices {id: path, group: "mine"|"other", name, address, icon: s, glyph: s,
  kind: s, connected: b, battery: i?, charging: b, low: b, critical: b, seconds: i?, busy: "connecting"|"disconnecting"|"pairing"?, error: s?}`
  in today's order (mine: connected then name; others: RSSI, re-sorted only when the set changes;
  unnamed and blocked hidden). Errors shown 8 s.
- Commands: `bluetooth.power {on}`, `.connect|.disconnect|.pair|.forget {device}`,
  `.cancel_pair`, and the front door's by-name form. Prompts `bt.*`.
- Covers bluetooth.md, bar Bluetooth, launcher Bluetooth Things, system.md 9.4. The sleep hook's
  power-off stays root's.
- **As built (read-only):** + state `bluetooth.bar {kind, devices: [s], glyph, tooltip}`; no agent, no discovery
  (the "other devices" are BlueZ's memory).
- **As built (acting, 2026-11-16):** in a core that may act: `bluetooth.power {on}`, `.connect|
  .disconnect|.pair|.forget {device}` (`busy` when the row is busy), `.cancel_pair`, and
  `bluetooth.front` (`send bluetooth connect|disconnect|pair|forget NAME`). Replies: connect
  `{connected, error?}`, disconnect `{disconnected, error?}`, pair `{paired, error?}` (answered
  when Pair ends; Trusted and Connect follow), power and forget `{}` or `failed` (also `error` in
  the state for 8 s). Rows `busy: "connecting"|"disconnecting"|"pairing"`, `error` (8 s). The agent
  is registered only around a pairing; prompts `bt.confirm|pin|passkey` {device, name, code},
  `bt.passkey_shown|pin_shown` {device, name, code, entered}. Discovery while `bluetooth` shows.

### 3.9 `audio`
- Owns: one PipeWire client. Library is a spike (Q4): libwireplumber 0.5 (the same
  default-nodes-api and mixer-api with the cubic scale Python uses) on a GLib thread, or native
  pipewire-rs. Everything else of this module does not depend on the choice.
  **As built (Q4 decided by the spike):** PipeWire's native protocol in pure Rust (`audio/pw.rs`,
  no libpipewire, no GLib), WirePlumber's two rules copied and pinned against the Python on a
  private PipeWire. Writes (P4): `wpctl` first.
- State `audio {ready: b, connecting: b, sink: {node: i, name, volume: f, muted: b}?, source: {…}?,
  bar: {glyph, tooltip}}`. Lists `audio.sinks`, `audio.sources` `{id: node name, node: i, label,
  icon: s, default: b}` (only plugged-in ports and no `node.link-group` unless default; duplicate
  labels numbered, as `shared/audio_endpoints.py`), `audio.streams` (subscribed while the Sound
  panel or media panel shows) `{id, node: i, label, detail: s?, icons: [s], volume: f, muted: b,
  pid: i?, running: b}`.
- Commands: `audio.set {node|kind, volume?, mute?}` (fire-and-forget latest wins while dragging;
  up from muted unmutes), `audio.nudge {kind, by: f}` -> `{value, before, muted, push}` (cap 1.0,
  "push" at the ends), `audio.toggle_mute {kind}`, `audio.default {kind, name}`.
  The pending-echo guard (0.5 s) stays.
  **As built (2026-11-17):** no `settings` any more: Sound Settings… (pavucontrol) is gone.
- **As built (acting, 2026-11-16):** `audio.set {node|kind, volume?, mute?}`,
  `audio.toggle_mute {kind}`, `audio.nudge {kind, by}` (clamped 0..1) -> `{}`, `audio.default
  {kind, name}`, all through `wpctl` (set-volume, set-mute, set-default by node id); a write
  shows in the topics before the reply and holds until PipeWire echoes it or 0.5 s pass. No
  default: `not_found`; PipeWire away: `unavailable`. The OSD reads the topic for its levels.
- **As built (effects, 2026-11-17):** state `audio.effects {devices: {node name: {preset, edited:
  b, rack: [stage]}}, presets: [s], ranges: {kind: {field: [min, max]}}, running: node name?,
  live: b, missing: [s], failed: s?}`, one entry per offered output. A stage is `{on: b, kind,
  …fields}`: `width {side}`, `bass {amount, up_to}`, `exciter {amount, from}`, `equalizer {input,
  bands: [{shape: bell|low_shelf|high_shelf|high_pass|low_pass|notch, freq, gain, q}]}`,
  `compressor {threshold, ratio, knee, attack, release, makeup}`, `multiband {low_until,
  high_from, bands: [3 × {on, threshold, ratio, attack, release, makeup}]}`, `limiter {input,
  ceiling, release}` (dB, Hz, ms). Commands (acting) -> `{}`: `audio.effects.preset {device,
  preset}`, `audio.effects.set|insert {device, path, value}`, `audio.effects.remove {device,
  path}`, `audio.effects.move {device, from, to}`; `path` is a JSON pointer into the rack
  (`/2/bands/1/gain`, `/-` appends; an inserted stage starts from its kind's values). Numbers are
  clamped to `ranges`; anything else that doesn't make a rack is `bad_request`. Setting a whole
  stage (`/3`) to `{kind}` resets it. Also `audio.effects.output {device, balance?, loud?}`,
  `.save {device, name}` (an own preset from the rack), `.forget {name}`, `.arrange {preset, before?}` (a preset's place among all of them; no `before`: last), `.bypass {on, input?}`; `output` also takes the microphone's `boost` (dB, 0..24) and `hear`. Device
  entries add `balance`, `loud`, `curve` (97 points, dB), `handles` (per stage: `[[freq, dB]]`
  for an equalizer), `transfers` (per stage: output dB for inputs `transfer_range` in 2 dB steps,
  compressor and limiter); top level adds `own_presets`, `preset_order` (built-ins and own, as arranged), `bypassed`.
- **As built (apps, 2026-11-17):** list `audio.recording` (apps using a mic, rows as
  `audio.streams`); stream rows add `balance` (-1 left .. 1 right) and `target` (the output or mic
  the app was sent to, else null) and `serial` (PipeWire's object serial). Commands `audio.route {node, to?}` (no `to`: follow the
  default), `audio.balance {node, balance}`.
- It replaces `pactl subscribe` + `pactl list sink-inputs` for the media module's hidden sources
  (check parity: "running" from node state vs pulse "not corked").
- Covers sound.md, osd.md volume/mic, bar sound, launcher sound Things, system.md 9.5.

### 3.10 `display`
- Owns: backlight (`/sys/class/backlight/*` first sorted; writes through logind
  `Session.SetBrightness`, values computed as `brightnessctl` does, floor `max(1, round(max*0.01))`;
  golden-tested against `brightnessctl --pretend`), keyboard backlight
  `samsung-galaxybook::kbd_backlight`, night light flag (inotify on
  `$XDG_RUNTIME_DIR/mars-nightlight-on`; switching runs `mars-nightlight on|off`), the lightbox
  boost (brightness to max while held, restored on release or disconnect).
- State `display {backlight: {device, value: i, max: i, level: f}?, kbd: {level: i, max: i}?,
  nightlight: b}`.
- Commands: `display.brightness {step: "up"|"down"|"+N"|"-N"} | {set: f}`, `display.kbd {level}`,
  `display.nightlight {on}`, `display.boost {on}`. Covers osd brightness, launcher Display Things,
  power's saver dimming, wifi lightbox, system.md 9.5.
- **As built (acting, 2026-11-16):** writes through `brightnessctl` (as the Python), not logind.
  `display.brightness {set: f}` and `display.nightlight {on}` act; `{step}`, `display.kbd` and
  `display.boost` don't yet (`unavailable`). **Now they do (part 2):** `{step}` is the OSD key's
  step without the pop-up; `display.kbd {level}` sets the keyboard LED; `display.boost {on}` eases
  to max in 8 steps of 25 ms and back (only if nobody changed it meanwhile), and back as well
  when the ui goes away while boosted. Each step is a brightnessctl write, not logind.

### 3.11 `osd`
- Owns: the action queue for keys (strict order, like `osd/panel.py:141-154`).
- Events `osd.show {kind: "level"|"message", icon, text?, value?, before?, muted?, push?: -1|0|1,
  number: b, steps?: i, control?: "sink"|"source"|"backlight"}` as `osd/actions.py` yields.
  **As built:** on the channel `osd`; `control` keeps the Python's names ("volume", "brightness",
  …; kept). Only `show` and `level` act so far.
- Commands: `osd.volume {step}`, `osd.mic {}`, `osd.brightness {step}`, `osd.player {cmd}`
  (play-pause: status after 50 ms, then icon + title; next/previous: "Next" at once, the new title
  after 300 ms), `osd.show {icon, text}`, `osd.level {icon, n, max}`. Other modules call the same
  internally (power profile changes, Fn lock, DND, copy code).
- The pill's springs, drag, scroll and "ignore pop-ups while the finger holds the bar" are ui.
  Covers osd.md actions; system.md 9.5.
- **As built (acting, 2026-11-16):** `osd.volume {step}` ("up", "down", "+N", "-N", "mute"),
  `osd.mic`, `osd.brightness {step}`, `osd.player {cmd}` act, in order, never merged when sent
  without an id; volume and mic go through `audio`'s commands (`--allow osd,audio`), the player
  through `media.control` (`--allow osd,media`), brightness through brightnessctl itself.

### 3.12 `hwkeys` (folds in two Python services)
- Owns: `/run/acpid.socket` (Fn+F11 0x6f -> `mars-toggle-camera`; Fn+F12 0x7f/0x80 -> OSD "Fn lock
  off/on"); the keyboard backlight hotkey fix (poll `brightness_hw_changed` POLLPRI, 150 ms settle,
  one step past the old level, OSD `level keyboard-brightness-symbolic N MAX`; 2 s idle re-read).
- Each part only runs if its file exists (today's `ConditionPathExists`). Reconnects to acpid.
- No topics. Covers system.md 2 rows `mars-fn-keys`, `mars-kbd-backlight-hotkey`.

### 3.13 `media`
- Owns: MPRIS on the session bus (players appearing and going, `Identity`, `GetConnectionUnixProcessID`
  retried every 30 s), the choice of player, position clocks (own counting; ask at most every 2 s;
  frozen detection 1.5 s; "lost" drop to 0), art and length remembered per track, YouTube
  thumbnails (`maxresdefault` then `mqdefault`), art cache `~/.cache/mars-media/` (sha1, 40 kept),
  `cava` (only while `media.wave` is subscribed and something plays), lyrics (LRCLIB, NetEase,
  SponsorBlock, caches of 500, 24 h misses, offline failures not cached), auto-sync (`pw-record` +
  `hear ID PATH` to `$XDG_RUNTIME_DIR/mars-dictate.sock`, while `media` is shown and the song has
  synced lyrics without a shift), hidden sources (from `audio.streams` and `/proc` ancestry).
- State `media.now {player: s?, status, title, subtitle, raw_title, bar_label, identity, length: f?,
  position: f, position_ts: ts, rate: 0|1, art: path?, accent: {dark: s?, light: s?}, tint: s,
  can: {play, pause, next, previous, seek}, hidden: b}`. The ui counts the position on from
  `position_ts`; core sends a new position only on a real change (seek, play, pause, a correction).
  List `media.players {id: instance, identity, title, sub, playing: b, hidden_of: s?}` (the tabs).
  State `media.lyrics {key, state: "none"|"loading"|"missing"|"plain"|"synced"|"words", source,
  tooltip, shift: f, caption: s?, caption_seq: i, plain: s?, lines: [{t: f, text, sub: s?,
  words: [{t, end, text}]?}]}`: **times already in the player's clock** (shift and SponsorBlock cuts
  applied), so the ui and locker only compare with the position (plus the 0.25 s lead).
  Stream `media.wave [f; 5]` raw 0..1 at cava's 20 fps; easing (rise 18/s, fall 6/s) is drawing.
- Commands: `media.control {cmd, player?}` (`next|previous` debounced 0.7 s), `media.seek {pos}`,
  `media.pick {player}`, `media.shift {by}`, `media.mark_line {index}`, `media.lyrics_retry`.
- Files kept for restarts: `$XDG_RUNTIME_DIR/mars-media-player`, `mars-media-tracks.json`,
  `mars-media-clock.json`, `mars-media-offset.json`, `mars-media-cava.conf`; `media.json`
  (`lyrics_open`, via `ui.pref.set`); `~/.cache/mars-media/{lyrics,nonmusic,autosync}`.
  Change: the file monitors between processes, the skip stamp file and `lock.sock` with its
  `.buf` frames go away (one process; the locker draws).
- Covers media.md all but drawing; bar title; osd player; lock screen feed; system.md 9.9.
- **As built (read-only):** `media.now` also has `bar_tooltip` (the bar title's tooltip: the
  track's own title, "artist · album", the player's name; golden-tested against the bar's
  `on_players`), `artist`, `album`, `tooltip` (the upload's own title when cleaned), `art_url`,
  `seekable`; `accent` and `tint` stay empty and `hidden` false (not built). `media.players` rows
  are `{id, identity, title, tab, active, hidden_of}`. `media.lyrics` has `lead`. Players in
  Playerctl's order (kept until parity is signed off). `media.wave`, auto-sync, cover downloads
  and the commands are not built; lookups replay only (`MARS_CORE_HTTP_REPLAY`).
- **As built (acting, 2026-11-16):** `media.control {cmd: play-pause|play|pause|stop|next|previous,
  debounce?: b}` (next/previous dropped within 0.7 s of the last unless `debounce: false`; the ui's
  panel buttons should send that, the bar's wheel not), `media.seek {pos}` (SetPosition), `media.pick
  {player}`, `media.shift {by: steps of 0.5 s}`, `media.mark_line {index}` (shift, `caption`,
  `caption_seq` in `media.lyrics`, saved in `mars-media-offset.json`). `media.lyrics_retry` not built.
  **Part 2:** `media.lyrics_retry` asks again when the shown song's lookup found nothing.
- **As built (panel, 2026-11-16):** `media.wave` (cava, 5 levels 0..1 at 20 fps, while `lock` or
  `media` shows and the player plays; core can't see a stream topic's subscribers); web covers
  downloaded with curl while `media` or `lock` shows, `accent {dark, light}` from the cover (Pillow's
  resize and median cut ported; PNG exact, JPEG within 8 per channel); hidden sources through
  `pactl` while `media` shows (not `audio.streams`: parity with streams.py first): rows with
  `hidden_of`, `media.pick {player: "stream:N"}` peeks (`media.now.hidden: true`, the bar's fields
  stay the player's); `ui.prefs` `media.*` saved in and read from `media.json`. `tint` stays empty.

### 3.14 `power` (folds in `mars-power-daemon`)
- Owns: netlink uevents (`power_supply`), `platform_profile` POLLPRI, the 30 s tick and its earlier
  deadlines, sysfs reads off the loop (an EC read can take ~110 ms), writes through the udev-granted
  files (profile, EPP, charge limit, firmware attributes), the input boost (raw `/dev/input/event*`
  reads while resting, 1.5 s hold), RAPL watts and coretemp (only while `power` is shown), history
  every 120 s, daily health, sleep reports, saver at 20 %, critical at 10 %, chargers, after-resume
  limit restore. Notifications through `notify.post`, OSD through `osd`.
- State `power.battery {present: b, battery: i, charging: b, low: b, critical: b, seconds: i?
  (the shape of util/charge.rs `shown`; low 20 and critical 10, off AC only), status, ac: b,
  draining: b, held: b, limit: i, watts: f, mode: s, glyph: s, panel_glyph: s,
  class: "charging"|"plugged"|"discharging", footer: s}; the UI words detail and tooltip
  (Format.laptopCharge, Format.laptopTooltip)` (ETA smoothing as `system.py:162-226`, shared by bar and
  panel). State `power.mode {profiles: [s], current: s, note: s, writable: b, error: s?}`.
  State `power.limit {supported: b, limit: i, once: b, hint: s}`. List `power.firmware {id, title,
  sub, glyph, on: b}`. State `power.details` (subscribed while details are open) `{history:
  [{t, c, ac, chg}], charger: s?, last_sleep: s?, capacity: s?}`. State `power.cpu` (while shown,
  every 2 s) `{text: s}` ("CPU  4.2 W · 51 °C"). State `power.awake {on: b, until: i?}` (Stay
  Awake; `until` in epoch seconds, null for until turned off).
- Commands: `power.mode {name}`, `power.limit {value}` (50-100 step 5; ctl checks the range too),
  `power.full_once {on}`, `power.firmware {id, on}`, `power.cpu_now` -> `{load, temp}` (bar tooltip),
  `power.awake {on, for_s?}` (acting only; `failed` when logind refuses the inhibitor).
- Files: `power.json`, `power-history.jsonl`, `power-health.jsonl` in `~/.local/state/mars`. The
  `power.lock` flock stays while the Python panel might still run; it can go after switch-over.
- Root: `70-mars-power.rules` (exists), `/etc/mars/galaxybook` (exists). Covers power.md, bar
  battery/CPU, launcher power Things, system.md 2 (power daemon) and 9.6.
- **As built (2026-11-16):** `power.details_open {on}` publishes `power.details` (read now, the
  history too) before its `ok` while `power` is shown; closing merges `{open: false}`. Observe mode
  keeps the choice in memory only; a core that may act also saves `details_open` in power.json
  (merged under power.lock's flock, as system.py's save_state). **As built (acting):**
  `power.mode|limit|full_once|firmware` write sysfs and power.json as the panel does, publish,
  then answer `{}` or `failed` with the panel's words. The daemon's half is not built.

### 3.15 `vpn` (folds in `mars-vpn-daemon`)
- Owns: `ip -o monitor link rule` (child), the SSID from `wifi` (in-process), its timers (tick 10 s
  connected / 3 s verifying, grace 25 s, stall 75 s, silent restart 45 s, backoff 10-300 s),
  `systemctl --no-ask-password start|stop|restart|reload-or-restart wg-quick@NAME` and
  `mars-vpn-killswitch@NAME`, `wg`, `ip route`, `journalctl` for the last error,
  `pkexec /etc/mars/vpn-helper import|remove` (its password arrives as an `auth` prompt), exit lookup
  (`am.i.mullvad.net`, then `ipinfo.io`; change: ureq instead of curl), Mullvad relay list, latency
  pings (`ping -c 1 -W 1`, up to 6 in parallel), import work dir in tmpfs 0700.
- State `vpn {kind: "on"|"off"|"connecting"|"wait"|"silent"|"bypassed"|"blocked", busy: s?,
  status: s (the hero line, including the "Connected · 5:02" clock refreshed every 1 s while shown),
  place: {key, title, provider, glyph}?, exit: {place, ip}?, killswitch: b, killswitch_busy: b,
  auto: b, trusted: [s], ssid: s?, servers: i, error: s?, helper_missing: b,
  bar: {glyph, class, tooltip}}`. List `vpn.places` (while the places page shows) `{id: key,
  kind: "provider"|"country"|"city"|"server", parent: s?, title, glyph, provider, search: s,
  here: b, pending: b}`. List `vpn.servers {id, title, sub, glyph}`.
- Commands: `vpn.up {place?}`, `vpn.down`, `vpn.toggle`, `vpn.pick {place}`, `vpn.killswitch {on}`,
  `vpn.auto {on}`, `vpn.trust|untrust {ssid?}`, `vpn.import {paths}` (paths from the ui's file
  dialog), `vpn.remove {names}`, `vpn.status` -> `{kind, text}`.
- Files: `~/.local/state/mars/vpn.json`, `vpn-places.json` (same formats, atomic, the "unreadable
  file moved aside" rule). Change: `$XDG_RUNTIME_DIR/mars-vpn/bar.json`, `daemon.pid` and SIGUSR1
  go away (one process). Root: unchanged helpers, units, polkit rule, networkd drop-in.
- Covers vpn.md, bar VPN, launcher VPN Things, system.md 2 (vpn daemon) and 9.7.
- **As built (read side, P2b; Q3 decided: folded into core):** reads the same files as today
  (/sys/class/net, /var/lib/mars-vpn/profiles.json, ~/.local/state/mars/vpn.json and
  vpn-places.json, /run/mars-vpn/killswitch), woken by `SUBSYSTEM=net` uevents (not `ip
  monitor`), inotify, a 3 s look at a silent tunnel's counters and its 12 s edge, 1 s while
  `vpn` is shown. State `vpn {ready, kind, name, cli, bar: {glyph, class, alt, tooltip}, badge,
  badge_on, badge_alert, line, line_error, line_tip?, power, power_sensitive, location, ip,
  server: {title, glyph, value}, here, killswitch, auto, on_demand, manage, servers: i, exit:
  {ip, city, country, cc, org, at, fresh}?, trusted: [s], ssid?, trust_offer?, helper_missing}`:
  the panel's main page as `refresh()` composes it (the field names are its widgets'), golden-
  tested with the bar's JSON, `mars-vpn status` and the places logic (`goldens/vpn.jsonl`).
  `busy`, `killswitch_busy` and `error` are absent until the acting half. List `vpn.places`
  `{id: key, kind: "country"|"city"|"server", parent?, provider, title, glyph, search, cities: i,
  here, pending}` and `vpn.servers {id, title, sub, glyph, names: [s]}`, both only while `vpn` is
  shown. The exit is the one the daemon saved, also when older than the panel's 600 s (core
  doesn't look it up yet). `vpn.status` answers; the rest is `denied` in observe mode.
  **As built (acting, 2026-11-16):** up, down, toggle, pick, killswitch, auto, trust, untrust
  and remove act as the panel and CLI do (vpn/CONTEXT.md), answering `{}` or `failed`; the Python
  daemon keeps running and is woken with SIGUSR1. `vpn.import` answers `unavailable`.

### 3.16 `session`
- Owns: logind on the system bus (`PrepareForSleep`; `LockedHint` if useful), the session actions
  (`mars-screen-lock`, `mars-sleep`, `uwsm stop`, `systemctl reboot|poweroff|hibernate`,
  detached), the locker's presence.
- State `session {locked: b, sleeping: b, resumed: ts?}`. Events `session.resumed` (the bar clock
  resyncs; today the bar's own `PrepareForSleep` subscription).
- **As built (read side, P2b):** `session {ready, locked, sleeping, resumed?, compositor:
  "notifier"|"none"}`. `locked` is Hyprland's `hyprland_lock_notifier_v1` (core's own small
  Wayland connection, the protocol hypridle follows; it covers any ext-session-lock locker, so
  hyprlock now and ours later) or a locker connected to core showing `lock`. Today's Python knew
  it from hyprlock connecting to the bar's canvas socket, which goes away. logind gives only
  `PrepareForSleep` (`LockedHint` is never set here: hyprlock doesn't set it). The event is
  `session.resumed {ts}` on the channel `session.events`. The bar's clock doesn't need it (the
  ui uses a CLOCK_REALTIME timerfd).
- Commands: `session.lock|sleep|logout|reboot|poweroff|hibernate` act now (`--allow session`), each
  starting its program detached and answering `{}`. The ui sends them after its
  160 ms fade (that delay is view timing). Covers session.md, launcher session Things.

### 3.17 `record`
- Owns: `/tmp/wf-recorder.pid` and `.start` (re-read on `send bar recording`, checked with
  `kill(pid, 0)` every 1 s only while recording).
- State `record {on: b, since: ts?, seconds: n}` (whole seconds, 1 s while on; the pill words it with Format.clock). **As built:** + `beat: b`
  (the glyph's dim half-second); `since` is float seconds as the pid file has it. Command `record.toggle`
  (runs `mars-toggle-screen-record`). Covers bar recording pill.

### 3.18 `claude`
- Owns: inotify on `~/.claude/sessions/` (or `$CLAUDE_CONFIG_DIR`; created if missing; 40 ms settle),
  a pidfd per session pid (`procStart` guard), transcript tails (256 KiB, cached by size+mtime;
  followed while `claude` is shown, 400 ms), `$XDG_RUNTIME_DIR/mars-shell/claude-seen.json`,
  the awake logic (`claude-busy` file text, watch of `sleep-due`, 60 s grace, 5 min checks, 3 h and
  15 % limits, `mars-sleep`), the jump (via `hypr`; `code --open-url
  vscode://anthropic.claude-code/open?session=ID` only when the running VS Code's socket matches),
  the notification `quiet` hook.
- List `claude.sessions {id: sessionId, pid: i, title, project, status: "busy"|"waiting"|"idle",
  permission: b, vscode: b, unseen: b, needs_you: b, sub: s, short: s (timed=False form),
  prompt: s?, badge: s?, icons: [s]}` in today's order. State `claude.summary {state:
  "needs"|"working"|"quiet", count: i, summary: s, unseen: b, asked: i, questions: i,
  busy_text: s?, tooltip: s}` (the ui hops Clawd when `asked` rises, waves when `questions` also
  rises). State `claude.popup {rows: [id], summary: s, seq: i}` (core decides spells, covered,
  fullscreen, "already waiting at start"); `rows` empty means no card.
- Commands: `claude.jump {id}` -> `{found: b}` (on not found the row's `sub` says "Its window
  wasn't found" for 2.5 s), `claude.mark_seen {ids}`, `claude.later`.
- Files kept (scripts read them): `claude-busy`, `sleep-due`, `claude-seen.json` in
  `$XDG_RUNTIME_DIR/mars-shell/`. Change: `mars-idle-sleep`'s "alive" check reads
  `$XDG_RUNTIME_DIR/mars-core.pid` (Q11). The locker shows `busy_text` from the topic.
- As built: `claude.jump` (focuses the local VS Code or terminal window, opens the chat link) and `claude.mark_seen` (writes the seen file) act with `--allow claude`; `claude.later` answers ok (no pop-up yet). Remote-SSH sessions (one ssh per `[SSH: host]` VS Code window, merged into `claude.sessions`, jumped to via that window) act only with `--allow claude`. Not built: awake logic, `claude.popup`.
- Covers claude.md (all but Clawd drawing), system.md 9.10.

### 3.19 `launcher`
- Owns: the app index (via `apps`), frecency `~/.local/state/mars/launcher.json` (12·log2(1+score),
  cap 25, half-life 3 days, last 20), windows (`hypr.clients`), VS Code projects (workspaceStorage,
  read per open), Things (built from the other modules' state in-process, acting through their
  commands: no reaching into other panels' objects), timers and reminders (`when.py` parsing,
  `~/.local/state/mars/timers.json` with flock, `systemd-run --user … mars-timer-ID` with the
  ExecStart changed to `mars-core-ctl ring ID` (Q8), re-arm at start, ring = remove entry, `pw-play`
  the freedesktop alarm, critical notification with "Snooze 5 min" handled in-process), calculator
  (Python-AST-equal arithmetic, guards, `qalc -t` 250 ms after typing stops, cache 64), extras
  (`?web`, `:sh`, colours, Unicode symbols), lookups (`:def`, translation, one request at a time,
  newest wins), key bindings (via `hypr.binds`).
- State `launcher.results {gen: i, pending: b, rows: [{id, title, sub: s?, caption: s,
  alt_hint: s?, prose: b, note: b, lead: {icons?: [s], path?: path, glyph?: s, swatch?: s,
  running: b}}]}` (at most 8; core keeps selection-by-key hints: `keep: s?`). List
  `launcher.timers {id, kind, label, due: ts, set: ts, length: s?, sub: s}` (also the calendar's).
- Commands: `launcher.query {gen, text}` (fire-and-forget; results for the newest `gen` only),
  `launcher.activate {gen, row, alt: b}` -> `{close: b, armed: b, title: s?}` (confirm rows arm on
  the first Enter), `launcher.ring {id}`, `launcher.snooze {kind, label}`,
  `launcher.cancel_timer {id}`. "Collected on each open" = when `launcher` enters `ui.shown`.
- Covers launcher.md all but the card; system.md 2 (transient timers), 9.11.
- **As built (2026-11-16, Things):** the Things are settings.py's, made from the topics `wifi`,
  `wifi.bar`, `wifi.networks`, `bluetooth.paired`, `audio`, `audio.sinks`, `display`, `vpn`,
  `vpn.places`, `power.mode`, `power.battery`, `wifi.hotspot`, `notify`, `media.now`,
  `inbox.recent`, rebuilt per source when one of them changes while `launcher` is shown (the
  results then come again with `keep: true`). `launcher.results {gen, rev, pending, keep, armed:
  [row id], rows}`: `rev` goes up whenever the rows change. `launcher.things` -> `{things: [{title,
  kind, sub, glyph, key, verbs, stated, weight, level, takes_level, confirm, act}]}` (reads).
  `launcher.activate {gen, row, alt?: b, rev?: i, token?}` (`denied` in observe mode, before anything):
  `token` goes on to the row's `spawn.*` steps;
  the row is looked up in the results of `rev` (else the newest of `gen`; gone: `not_found`).
  **A confirm row (Restart, Shut down, Log out, Hibernate, a timer's cancel) is armed by the first
  activate: reply `{close: false, armed: true, title: CONFIRM}` and its id in `armed`; a second
  activate of the same row, while the rows haven't changed, is the go-ahead** (today's
  panel.py: the arm lives on the row and dies when the rows are made anew, so a keystroke or a
  slow answer joining disarms; so here a new `gen` or changed rows clear `armed`). The ui sends
  activate on every Enter and draws `title` (or `confirm` for ids in `armed`); it doesn't arm by
  itself. A note row: `{close: false}`. Otherwise `{close: true, do: {steps: [{do, args}],
  on_fail?: {app, summary}}}`: the steps are core commands sent in order from a task (each after the
  one before worked; `ui.open {panel, args}` goes out as the ui event at once); the reply doesn't
  wait for them. The verbs are the owning modules' (the translation is in
  `daemon/src/modules/launcher/CONTEXT.md`); most aren't built yet and answer an error, logged.
  Rows other than Things and a project's Shift+Enter (`spawn.cmd {argv: [], terminal: true,
  folder}`) answer `unavailable`.
- **As built (acting, 2026-11-16):** apps (`spawn.app {desktop_id, action?}`, a Terminal=true
  entry as `spawn.cmd {argv, terminal: true}`), a running app's Shift+Enter, and a project without
  a window (`spawn.cmd {argv: [code, PATH], app: true}`) act and count a use in `launcher.json`.
  Still `unavailable`: windows (and a running app's or open project's Enter: going to a window
  needs `hypr.focus_window`), copy rows (calculator, colours, symbols, lookups), web links, `:sh`,
  key bindings, timers. **Part 2: all act now** (`--allow launcher` plus the module of each step):
  windows and a running app's or open project's Enter `hypr.focus_window {address}`; copy rows
  `clipboard.copy {text}`; web `spawn.open {uri}`; `:sh` `spawn.cmd {argv: [$SHELL, -c, CMD], app:
  true}` (Shift: `{argv: [$SHELL, -c, "CMD; exec $SHELL"], terminal: true}`); bindings
  `hypr.run_binding {keys}`; a new timer `launcher.set_timer {kind, label, length, due}`. The
  look-ups' rows don't exist yet (`:def`/`:de` not built). `launcher.ring {id}`,
  `launcher.snooze {kind, label}`, `launcher.cancel_timer {id}` act (launcher/CONTEXT.md
  "Keeping timers"); pending timers systemd forgot are set again when the module starts.
- **As built (2026-11-18, Zen pages):** rows `page:URL` (caption `Bookmark` or `History`, sub the
  site, history with "visited …", lead Zen's icon) from a copy of Zen's `places.sqlite` and its
  WAL, refreshed at the first lookup of each open. They join `launcher.results` after the first
  answer to a query (`pending` until then, `keep` unless the first row changed). Enter:
  `spawn.cmd {argv: [zen-browser, URL], app: true}`. Ranking and limits: launcher/CONTEXT.md
  "Pages from Zen".
- **As built (2026-11-18, Zen tabs):** rows `tab:PID:ID` (caption `Switch to Tab`, sub the site
  and the Zen space, lead Zen's icon, `running`), asked once per open from each
  `$XDG_RUNTIME_DIR/mars-zen/<pid>.sock` (the hook's protocol: launcher/CONTEXT.md "Open tabs in
  Zen"). Enter: `launcher.focus_tab {zen: pid, tab: id}` (acting): Zen selects the tab, then
  `hypr.focus_window` on that pid's window; answers `failed` when Zen refuses or says nothing,
  `not_found` when no window of that pid fits.
- **As built (2026-11-18, Steam games):** rows `steam:APPID` (caption `Game`, sub "played …",
  lead the icon of Steam's own shortcut or the one Steam cached), read from Steam's library at
  each open. They take the place of the `app:` rows of Steam's shortcuts. Enter:
  `spawn.cmd {argv: [steam, steam://rungameid/APPID], app: true}`; a running game's (caption
  `Running`) is `hypr.focus_window`. What is read and why: launcher/steam/CONTEXT.md.

### 3.20 `calendar`
- Owns: `~/.config/mars/calendars` (0600, header line), cache `~/.cache/mars/calendars/` (0700,
  sha256-24 names, 0600 files), downloads every 10 min while a `calendar.events/*` topic is
  subscribed (20 s timeout, `BEGIN:VCALENDAR` check), iCal expansion (repeats, cancelled, declined
  by `X-WR-CALNAME` address, `X-WR-TIMEZONE`, floating times), meeting links.
- List `calendar.list {id: hash, name, color}` (the secret URL never leaves core). List
  `calendar.events/FROM/TO {id: "start|title", title, start: ts, end: ts, all_day: b, color,
  link: s?, past: b, join: "hidden"|"pill"|"primary"}` with timers from `launcher.timers` merged in
  as rows of kind `timer`. State `calendar {loading: b, next: {…}?, add: {busy: b, error: s?}}`.
- Commands: `calendar.add {url}` (errors "Already added", "That link isn't a calendar", "Couldn't
  open that link"; least-used colour; name from `X-WR-CALNAME`), `calendar.remove {id}` (deletes its
  cache), `calendar.join {id}`, `calendar.refresh`. The clipboard prefill is read by the ui (it needs
  a focused surface) and passed as `url`.
- Covers calendar.md events.py and timers in the agenda.
- **As built (acting, 2026-11-16):** `calendar.add {url}`, `calendar.remove {id}` and
  `calendar.join {id, token?}` act (`--allow calendar`); add's errors come back as code `failed` with
  the panel's words; join opens the gathered event's own link (the ui's `link` is ignored) as
  `spawn.open` does. `calendar.refresh` downloads every calendar now (code `failed` only when all fail); while
  `calendar` is in `ui.shown` the same download runs on showing and every 10 min, only on a
  core that may act. A failed download keeps the cached file.
  The state has no `add` member: the ui keeps its own busy flag (calendar/CONTEXT.md).

### 3.21 `clipboard`
- Owns: `cliphist -preview-width 400 list|decode|delete`, `wl-copy [--type MIME]` (spawned detached,
  not killed with core), `wtype -M ctrl -k v -m ctrl`, thumbnails `~/.cache/mars/clipthumbs/`
  (200, key = id + preview hash; `ffmpeg` for video; image decode off the loop). **As built:**
  every picture through `ffmpeg` (no `image` crate), a copied SVG file through `rsvg-convert` at
  90 dpi (GdkPixbuf's SVG loader is librsvg too).
- List `clipboard.items` (only while subscribed; read fresh each time, dropped after)
  `{id, kind: "text"|"image"|"files"|"color", preview: s, haystack: s, thumb: path?, color: s?,
  folder: s?}`. State `clipboard {state: "loading"|"ready"|"error", error: s?, total: i}`.
- Commands: `clipboard.paste {id}` (sent by the ui after its exit animation, as today),
  `clipboard.copy {id}`, `clipboard.delete {id}`. The AND-of-words filter over `haystack` is the
  ui's (4.2). Covers clipboard.md.
- **As built (acting, 2026-11-16):** `clipboard.copy {id}` and `clipboard.paste {id}` act (ids of
  the last opening, kept after it closes); paste presses Ctrl+V no sooner than 120 ms after it was
  asked. `clipboard.delete` isn't built. **Part 2:** `clipboard.delete {id}` (`cliphist delete`
  fed the item's line; the row goes), `clipboard.copy {text}` (`wl-copy -- TEXT`, the Inbox's).

### 3.22 `emoji`
- Owns: `~/.local/share/mars/data/emoji.tsv`, `kaomoji.tsv`, usage and tones
  `~/.local/state/mars/emoji.json` (shared with the inbox composer), the Kitchen list
  `~/.cache/mars/emoji-kitchen-v2.tsv` (one-time download, held only while used) and stickers
  `~/.cache/mars/emoji-kitchen/`, placement (`hypr.caret`, then pointer/window fallbacks, clamped to
  the monitor), typing (`$XDG_RUNTIME_DIR/mars-caret.sock` first, `wtype` fallback), copy (`wl-copy`,
  PNG for stickers).
- List `emoji.table` (static, subscribed while the picker or composer needs it) `{id: glyph,
  name, group, tones: b, keywords: s}`. State `emoji.results {gen, ids: [s], title: s}`. State
  `emoji.kitchen {state, msg: s?}`. List `emoji.mixes/GLYPH {id, path?}`. **As built:** + list
  `emoji.kaomoji`; `emoji.table` is 1,923 rows, published once and again only when a skin tone
  changes; `emoji.kitchen` carries the Kitchen's list while it shows; `emoji.mixes/GLYPH` and the
  output commands are not built; `emoji.suggest` (the composer's) is.
  **As built (core small items):** `emoji.table` rows have `mix: b` (whether the emoji has Kitchen
  mixes: the "⌃K mix" hint), from the Kitchen list's first fields, read at start and when the file
  changes; no list: every emoji `true` (kitchen_has()'s "offer it"). `emoji.mixes/GLYPH` (GLYPH
  percent-encoded, as in the table or without U+FE0F) is a list `{id: the sticker's gstatic path, as
  in `emoji.results`' mix items' `path`, partner, name, path?: the PNG in
  `$XDG_CACHE_HOME/mars/emoji-kitchen/`}`, in the Kitchen tab's order; following one loads the
  Kitchen's list (it is filled when the list is read; not an emoji: empty). `emoji.sticker {id}` ->
  `{path}` downloads one of an open `emoji.mixes`' stickers (only those: `not_found` otherwise) with
  curl, six at a time, as the Python fetches a cell's picture when it is drawn; the row gets `path`;
  it acts (writes the cache, reaches the network): `denied` in observe mode, `failed` "couldn't
  download it". `emoji.place {width, height, typed?: b (default true)}` -> `{monitor, x, y, origin:
  [x, y]}`: place.py's placement() (monitor-local logical px of the picker's top-left, the point in it
  it grows from), from read-only `j/` queries, so a dev core answers it. Still not built: `emoji.type`,
  `.copy`, `.use`, `.tone`, `.paste_sticker`, `.build_data`, downloading the Kitchen's list.
- Commands: `emoji.query {gen, text, tab}`, `emoji.place` -> `{monitor, x, y}`, `emoji.type
  {text}` (sent after the picker left; core waits 60 ms more), `emoji.copy {text}`, `emoji.use
  {glyph}`, `emoji.tone {glyph, tone}`, `emoji.sticker {id}` -> `{path}`, `emoji.paste_sticker {id}`,
  `emoji.build_data {csv}` (ctl only).
- Covers emoji.md data, placement and output; the inbox's ":word" suggestions use the same commands.
- **As built (acting, 2026-11-16):** `emoji.type {text}` (mars-caret first, else wtype 110 ms after
  the ask), `emoji.copy {text}` (wl-copy) and `emoji.use {glyph}` (frecency into `emoji.json`) act.
  `emoji.tone`, `emoji.paste_sticker`, `emoji.build_data` and the Kitchen list's download don't.
  **Part 2:** `emoji.tone {glyph, tone: 0-5}` and `emoji.paste_sticker {id, copy?: b}` (PNG to
  wl-copy, then Ctrl+V 110 ms after the ask unless `copy`; a sticker of the last closed mixes
  topic still counts) act.

### 3.23 `dictate` (bridge; mars-dictate itself stays Python)
- Owns: the receiving end of mars-dictate's `send dictate …` datagrams (front door), the Dictation
  window's files in `~/.local/share/mars-dictate/` (`settings.json`, `words.tsv`, `snippets.tsv`,
  `history.jsonl` under `history.lock` flock; formats and headers as `dictate/store.py`; directory
  watch, 120 ms settle).
- State `dictate.pill {mode: null|"listening"|"loading"|"hands-free"|"working"|"done"|"message",
  live: s, message: {icon, text, role, chip: s?}?, learned: {heard, meant}?, seq: i}`. Stream
  `dictate.level f` (0..1, the learned noise floor applied in core: the zeros-and-ramp rule of
  `dictate/panel.py:37-49` is signal logic). **As built:** `dictate.pill` and `dictate.level`
  (and the pill's Undo). **As built (2026-11-16):** the window's lists, settings and commands
  below, all of them; history rows also carry `day` ("Today", "Yesterday", "Friday 14 November")
  and `sub` ("09:41 · Firefox"), what the window's headers and sub lines show.
  Lists `dictate.history {id, t: ts, text, app, icons}`,
  `dictate.words {id: heard, meant}`, `dictate.snippets {id: phrase, text}`; state
  `dictate.settings {…}` (unknown keys kept on write: a fix of `store.py:52-66`, noted).
- Commands: `dictate.setting {key, value}`, `dictate.word_add|word_remove`, `dictate.snippet_add|
  snippet_remove`, `dictate.forget {t}`, `dictate.history_clear`, `dictate.undo_learned {heard,
  meant}`, `dictate.copy {text}`. All act (`denied` in observe mode); a bad argument is
  `bad_request`, a failed write or `wl-copy` is `failed`. `word_remove` and `snippet_remove`
  answer `{removed}`; the setting's key must be one of settings.json's eight and its value of
  that key's kind. Covers dictate.md (not the pill drawing), system.md 5 (dictate's
  shell side).

### 3.24 `inbox` (bridge to the separate Rust daemons)
- Owns: discovery of `org.mars.Inbox.*` (`ListNames` + `NameOwnerChanged`, Demo hidden unless the
  dev profile), `GetAll` + `PropertiesChanged`, all signals, accounts
  (`systemctl --user reset-failed|enable --now|disable --now mars-inbox@ID`, 30 s add timeout),
  the bar count, `recent` chats for the launcher (on connect and 3 s after `ChatChanged`/`History`),
  `Open(chat)` routing (-> `ui.open {panel: "inbox", args: [svc, chat]}`, starting the ui if needed),
  the call (`Call` property), Nominatim place search, pasted pictures to `~/.cache/mars/inbox/pasted/`.
- List `inbox.services {id: service, name, state, pairing_code: s?, account: s?, unread: i}`.
  State `inbox.call {…the Call dict…, pipes as paths}`. List `inbox.chats/SVC` (while shown).
  List `inbox.thread/SVC/CHAT` (while shown; window of the newest 50, grown by `inbox.more`):
  messages merged from `ListMessages` and the signals `Message`, `Status`, `Deleted`, `Progress`,
  `Checked`, with today's `sent_id`/text matching for our own sends (`thread.py:818-849`).
- Commands: typed ones for the common paths (`inbox.send`, `inbox.more`, `inbox.read`,
  `inbox.viewing` heartbeat every 20 s while attended, `inbox.react`, `inbox.media`, …) and
  `inbox.call_method {service, method, args: […]}`, a passthrough that converts JSON to the method's
  D-Bus signature from introspection, for the long tail (about 80 methods). Events
  `inbox.signal {service, name, args}` for what is not yet in a topic.
- The ui decodes call video from the pipe paths and plays voice/video files itself (view work).
- Covers inbox.md system interfaces and background work; system.md 9.13.
- **As built (read side, P2b):** `inbox.services` rows `{id: service, name, bus, state, unread,
  pairing_code, account}` sorted by name (client.py's Services), state `inbox.bar {on, unread,
  state: "quiet"|"unread"|"away", tooltip, glyph}` (the bar icon's `Feed.view()`, golden-tested),
  state `inbox.call` (the Call dict with `service` and `on: true`, or `{on: false}`: a state topic
  can't keep a null key). Discovery by ListNames + NameOwnerChanged (arg0namespace), properties by
  GetAll (never auto-starting) + PropertiesChanged; no other method is called, so nothing is
  sent, marked read or changed on a real account (tested with a fake daemon that logs every
  method). The Demo daemon is listed in the dev and test profiles. `recent`, chats, threads, the
  call's pipes, the passthrough and every `inbox.*` command are not built (`denied` in observe
  mode).
- **As built (read side, P2c):** the ui reaches the daemons only through core (question 2). Every
  call goes through one gate (`modules/inbox/bridge.rs`): the reads (the dev host's READ_ONLY list
  less Media, Stream, ViewingTopic) always; those three (they write into the daemon's cache, or move
  what it fetches) only in a core that may act, never a dev core; nothing else in this build (every
  call that acts on an account, MoreHistory and Viewing and MarkRead too, is held back). Always
  NoAutoStart. Topics (row ids are strings; ids of rows that aren't chats or messages start with `#`):
  - state `inbox.overview {empty, views: [{view, glyph, name, unread, in_all}|null], status_services}`:
    the peek's empty text, the switcher's lines (null: the divider). `in_all` is
    false for an account hidden from All by `inbox.show_in_all {service, shown}` (answers `{}`).
  - list `inbox.recent`: each connected service's latest 40 chats (the launcher's "Message Alice"),
    asked as it connects and 3 s after ChatChanged/History; rows are the daemon's chat dicts with
    `id: "SERVICE/CHAT"`, `chat` (the daemon's id), `service`; services by name.
  - list `inbox.chats/peek[/LIMIT]` (the newest LIMIT first, pinned or not; default 7; a last row
    `{type: "more"}` when older ones exist) and `inbox.chats/VIEW[/LIMIT[/MODE]]`
    (VIEW `you` | `all` | a service; LIMIT default 80; MODE `archived`, `search/QUERY`, `folder/N`):
    rows `{type: "chat", id: "SERVICE/CHAT", chat, service, …the chat dict…, when, line, count,
    count_shown, dot, for_you, badge?}`, `{type: "heading", text}` (For you's), `{type: "vacancy",
    text}` (the window's vacancy line; the peek's empty text), `{type: "more"}` (a service gave all
    asked for: grow LIMIT). Kept as chats.py's ChatList keeps them (update in place on ChatChanged,
    asked again when its rules say), republished at midnight (`when`).
  - list `inbox.thread/SERVICE/CHAT`: `{type: "day", text}`, `{type: "unread", text}`, `{type: "msg",
    id, run, grid?: [messages drawn in its album grid], …the message dict…}`, `{type: "typing"}` last;
    state `inbox.chat/SERVICE/CHAT {loading, more, about, typing, chat, pins: [{id, line}], calls,
    waiting?}`. Either topic opens the conversation (GetChat, then today's Thread.open); `media`,
    `thumb`, `poster` are the daemon's file paths (photos fetched by themselves by a core that may act).
  - list `inbox.status` (WhatsApp's Status strip, loaded while `messages` is shown): `{id:
    "SERVICE/SENDER", service, sender, me, name, picture, muted, unseen, latest, first_unseen, short,
    tooltip, posts}`; a post is its message (`ts` in seconds, worded by the ui) with `unseen` (someone else's, not yet looked
    at: what `inbox.view_status` takes).
  - events `inbox`: `inbox.signal {service, name, args}` for every signal; Open also as `ui.open
    {panel: "inbox", args: [service, chat]}`.
  - commands: `inbox.more {service, chat}` → `{asked}` (the page before; the ui sends it near the
    top while `more`), `inbox.reload {topic}`, `inbox.attend {service, chat, attended, bottom}` (the
    unread rules' inputs; what they'd send is held back), `inbox.call_method {service, method, args}`
    → `{result}` (the gate's reads; `failed` with the daemon's message). Every other `inbox.*`:
    `denied` in observe mode, `unavailable` otherwise (the acting half).
- **As built (acting, 2026-11-16):** a core that may act (never a dev core) calls the thread's
  MarkRead, MoreHistory and Viewing (every 20 s while attended, `""` when it goes) and fetches
  pictures. `inbox.call_method` also takes SendText, React, MarkRead, MoreHistory, Viewing,
  ViewStatus, MuteStatus, Media, MediaAsked, Stream, ViewingTopic. Typed: `inbox.send {service,
  chat, text, reply_to?, preview?}` (your message shows at once as `sending-N`, status 0, and
  becomes the daemon's under its id; kept as failed if not sent), `inbox.mark_read {service, chat}`,
  `inbox.react {service, chat, message, emoji}`, `inbox.media {service, chat, message, asked?}`,
  `inbox.view_status {service, id}` (someone else's unseen post only, else `not_found`),
  `inbox.mute_status {service, sender, muted}` (the strip follows once the daemon agrees); each
  → `{result}` or `failed`. The rest came next (below).
- **As built (conversation, 2026-11-16):** message rows of `inbox.thread/SVC/CHAT` also carry
  bubble.py's words (golden-tested): `rich` (StyledText after the caption rules; inbox/CONTEXT.md),
  `stamp` ("★ edited 14:02", a channel's views first), `ticks` (`sending|sent|delivered|read|
  failed`, yours), `big`, `code`, `who` + `hue` (groups, theirs), `reaction_pills [{emoji, count,
  mine}]`, `length_seconds` (voice, audio), `video_seconds` + `video_size` (bytes), `doc_size` (bytes), `moment` + `caption` (photos, videos),
  `progress` (an asked fetch: "0%".."100%", the stamp "Fetching…" meanwhile), cards' `wide`,
  `site`, `href`, `doc_kind`, `doc_line`, `contacts [{name, number, chat}]`, `place_line`,
  `map_tiles [{path, x, y}]` (OSM, cached in ~/.cache/mars/maps), a poll's `asks` + `total`, and
  yours `edit_until` + `delete_until` (unix s). `inbox.thread/SVC/CHAT/N`: a forum topic's
  messages alone (ViewingTopic). List `inbox.folders/SVC {id, key, name, count}` ("All" first).
  `inbox.chats` rows with `badge` also have `badge_tint`, overview views a `tint` (the app's colour
  role), status posts an `ago`. Reads a dev core answers: `inbox.search {service, chat, query}` →
  `{rows: [{id, ts, when, words}], said}`, `inbox.message_info {service, chat, message}` →
  `{sections: [{title, rows: [{name, when}]}]}`, `inbox.starred {}` → `{rows: [{service, chat,
  chat_name, id, ts, when, words}]}`, `inbox.chat_info {service, chat}` → `{name, picture, group,
  sub, about, made, expiration, expiration_name, lengths, can_invite, admin, blocked, members:
  [{id, name, picture, role, role_name, you}]}`, `inbox.place_search {query}` → `{places: [{name,
  address, latitude, longitude}]}` (Nominatim). Acting (a core that may act): `inbox.send {..,
  text, mentions, reply_to, preview}` (an unsent one stays, failed, its id in the error's
  `detail.message`), `send_again|drop_unsent {message}`, `edit {message, text, mentions}`,
  `delete {message, everyone}` (status@broadcast: DeleteStatus), `forward {message, to}`,
  `star {message, starred}`, `pin_message {message, length: day|week|month|""}`, `vote {message,
  options}`, `press {message, row, column}` → `{answer}`, `fetch {message, open}` → `{path}`,
  `played`, `typing {what}` (told every 8 s at most, taken back 5 s after the last), `record`,
  `stop_recording {send}`, `send_file {path, text, mentions}`, `send_poll {question, options,
  selectable}`, `send_contact {person}`, `send_place {latitude, longitude, name, address}`,
  `choose_file {}` / `pick_file {purpose}` → `{path}` (the portal), `pin {pinned}`, `archive
  {archived}`, `mute {seconds}` (-1 always, 0 unmuted), `mark_unread`, `set_expiration {length}`,
  `invite_link` → `{link}`, `block {blocked}`, `leave`, `change_member {member, to}`,
  `status_post {text, background} | {path, caption}`, `account_add {unit}`, `account_remove
  {name}`, `account_password {service, password}`, `call_start {video}`, `call_answer`,
  `call_hang_up`, `call_mute|camera|share|hand {on}`, `call_react {emoji}`, `call_add {chat}`.
State `inbox.accounts {installed, accounts: [{name, unit, glyph, tint, sub, sub_error, dot, word, trail, ask: scan|password|sign_in|signed_out|"", state, qr, steps, hint}], addable: [{unit, name, glyph, tint, sub, adding, error}]}` follows the daemons and the add/remove verbs.
- **As built (Gmail, 2026-11-18):** the daemon `org.mars.Inbox.Gmail` (unit `mars-inbox@gmail`).
  `inbox.accounts`: Gmail is addable (`sub` "Sign in with an app password"); its row in State
  "sign-in" has `ask: "sign_in"`, `hint` (the address last used, from PairingCode), `word` "Needs
  signing in", `dot` "attention", `trail` "", three `steps`. `inbox.account_sign_in {service,
  address, password}` -> SignIn (acting; `failed` carries the daemon's words; the password never
  reaches the command log). `inbox.chat/SVC/CHAT`'s `chat.kind` is "mail" for a Gmail thread;
  each `type: "msg"` row of its `inbox.thread/SVC/CHAT` also has `mail {subject, from, address,
  to, cc, when, rich, attachments: [{index, name, size (bytes), glyph}], starred, original}`: `to` and
  `cc` one line each of names ("me, Alice Jones, frank@example.com": the name, else the address,
  "me" for the account's own; "" for none), `when` "18 Nov 2026, 14:02", `rich` Qt RichText (the
  daemon's cleaned html, else the plain text escaped with links and `<br>`), `size` "0.2 MB"
  ("" when unknown), `original` true when there is html. Acting: `inbox.reply {service, chat,
  message, text, everyone, files}` (shown at once as `sending-N` of kind "mail", as
  `inbox.send`; `send_again` repeats it), `inbox.attachment {service, chat, message, index}` and
  `inbox.original {service, chat, message}` -> `{path}`, the file opened through `spawn.open`.
- **As built (Gmail, part 2, 2026-11-18):** a mail's `mail` object also has `quote` (the quoted
  history cut off the body: the daemon's `quote_html`, else `quote` escaped with links, as `rich`;
  "" for none). `inbox.folders/SVC` rows have `label` (true for an app that writes mail's ids from
  1000 up: the account's labels), and a mail app's first row is "Inbox" (key 0) where others' is
  "All"; asked again on the service's `History("")`. List `inbox.chats/SVC/LIMIT/find/Q` (an
  account view only; else empty): FindChats(Q, LIMIT), the account's own search, rows as a
  folder's (archived included; listed chats change in place on ChatChanged, nothing else comes
  in; `more` when the answer was full). A mail app's `folder/N` lists keep their rows the same way.
  `inbox.overview` views have `finds` and `compose` (true for an app that writes mail: Gmail).
  `inbox.chat/SVC/CHAT` has `labels` (the chat's label names, [] for none), and its `chat.labels`
  and `chat.draft` follow ChatChanged. `inbox.chats` rows have `draft` (the chat's draft text, ""
  for none). Commands, for an app that writes mail only (`unavailable` "WhatsApp can't"
  otherwise): `inbox.label {service, chat, label, on}` -> `{result}` (acting; Label);
  `inbox.draft {service, chat}` -> the draft `{message, everyone, to, cc, bcc, subject, text,
  files}` or `{}` (Draft; it fetches the attachments into the daemon's cache, so `denied` in a dev
  core); `inbox.save_draft {service, chat, message, everyone, to, cc, bcc, subject, text, files}`
  -> `{chat}` (the thread the draft lives in; `chat` "" for a new mail's first save) and
  `inbox.drop_draft {service, chat}` -> `{result}`, both acting but quiet (a failure is logged and
  answered `failed`; the ui shows no wait and no error); `inbox.compose {service, to, cc, bcc,
  subject, text, files, chat}` -> `{chat}` (acting; the sent mail's thread, "" when Gmail hasn't
  filed it yet; `bad_request` with nobody in to, cc and bcc); `inbox.people {service, query}` ->
  `[{name, address, line}]`, at most 8, `line` "Name <address>" or the address (a read).
  Not built: `overview.accounts_first`, the chat's
  `subtitle`, `inbox.call`'s `line`, a post's "Seen by N".
- **As built (Slack, milestone 1, 2026-11-18):** the daemon `org.mars.Inbox.Slack` (unit
  `mars-inbox@slack`, `slack2`, ...). The app Slack (glyph U+F04B1, tint `purple`) has
  `replies`, `availability` and `pauses`; `inbox.overview` views carry those three, and
  `picture`. A daemon's `Title` and `Picture` name its account wherever it is named: the view's
  `name`, the bar's tooltip, `inbox.call`'s `service_name`, the Accounts row's `title` (its
  `picture` beside it). Accounts rows also have `workspaces` ([] unless asked); a Slack row in
  State "sign-in" has `ask: "workspace"` with `workspaces: [{id, name, domain, picture,
  taken}]` (Workspaces; `taken`: another Slack account's `Account` is that domain), `ask:
  "zen"` when none is signed in in Zen (asked again every 10 s while the window shows, and as it
  shows), `ask: ""` until Workspaces answered. `inbox.reload
  {topic: "inbox.accounts"}` asks Workspaces again; `inbox.account_workspace {service, id}` ->
  ChooseWorkspace (acting). List `inbox.replies/SVC/CHAT/PARENT`: the parent as `{type: "msg",
  id: PARENT, head: true, run: false, ...}` (once known: from ListReplies' page that reaches the
  first reply, a held copy in an open conversation, or its Message), `{id: "#count", type:
  "count", text: "3 replies"}`, then the replies as `inbox.thread`'s rows (the unread line says
  "N unread replies"). State `inbox.replies_head/SVC/CHAT/PARENT {loading, more, following,
  count, chat_name, typing}` (`chat_name` "#general" for a channel or private one, a DM's name
  as is). Either opens the replies (GetChat, ListReplies(chat, parent,
  before, 40) paged as ListMessages, ViewingReplies(chat, parent) while attended and every 20 s,
  ViewingReplies("", "") as attention goes or the last replies of that service close (another
  still on screen is told again),
  MarkRepliesRead(chat, parent) as the newest is seen; no Pins, no MoreHistory). A Message with
  a `parent` (and no `origin`) goes to those replies and to the chat only with `in_chat`; a
  parent's Message updates the head. Deleted, Status, Progress, Activity and Presence go to the
  chat and all its open replies. `inbox.thread` rows: `replies {count, people: [{name,
  picture}], last_at (ms; the ui words "Last reply 2 h ago"),
  unread, following}` (null when the message's `replies` is 0, absent when it has none),
  `in_chat_line` ("replied to a thread: " and the parent's first 60 characters, or "replied to
  a thread" when the parent isn't loaded) on a reply shown in the chat, and `in_chat_rich`, the
  same line as StyledText through the message markup (custom emoji as their `<img>`, mentions
  as names); a listed-elsewhere row
  (`origin` set) has `opens {chat, parent, message}` (parent: its own, or its id when it has
  replies, else "") and, on Activity, `activity_line` ("mentioned you", "reacted ✅️ to yours",
  "replied", "invited you"); rows of different origins never make a run. `rich`: each named
  link (`links`) `<a href="ADDRESS">words</a>` (whole words, one occurrence per link), each
  custom emoji (`emoji`) `<img src="file://PATH" width="18" height="18">`, a mention whose `mention_ids` entry is a channel
  (C… or G…) `<a href="mention:N"><b>#name</b></a>`; `reaction_pills` mark `mine` from `yours`
  (else `reacted`) and carry `picture` for a custom one. `inbox.chat/SVC/CHAT` has `replies`
  (the app has them). Commands take `parent` to address the replies: `inbox.send {.., parent,
  in_chat}` -> SendReply (shown at once as `sending-N` in the replies, with `parent` and
  `in_chat`), `inbox.send_file {.., parent, in_chat}` -> SendReplyFile, `inbox.more`,
  `inbox.attend`, `inbox.typing` (Typing(chat, what) as for the chat), `inbox.fetch`,
  `send_again`, `drop_unsent`; `inbox.record` with a parent answers `unavailable`.
  `inbox.follow {service, chat, parent, on}` -> Follow -> `{result}`. For an app with replies,
  `inbox.chats/all` and `/you` (no search, folder or archive) and `inbox.chats/peek` list a chat
  of kind "channel" or "private" only while it is for you, marked, or `loud` with something
  unread, and the listed-elsewhere chats (kinds "threads", "activity", "scheduled") only while
  their `unread` is above 0; DMs and group DMs as always, and the account's own view lists
  everything. A ChatChanged that takes a listed chat out asks that list again. Rows of a list
  with badges (all, you, peek) also carry `badge_picture` (the account's `Picture`) when it has
  one. The signal `OpenReplies(chat, parent)` (a reply's notification was clicked; the daemon
  sends `Open(chat)` too) goes to the UI as `ui.open {panel: "inbox", args: [service, chat,
  "replies", parent]}`. Gate reads: ListReplies,
  Workspaces, Reactors (typed, for `call_method`). Not built: RecordReply, Reactors' hover
  line (availability, the DND ask and `sender_emoji`: milestone 2, below).
- **As built (Slack, milestone 2, 2026-11-18):** statuses, for an app with `availability`
  (Slack; every other app's rows and states are as before). Chat rows of `inbox.chats/...` whose
  chat has a `person` carry that person's availability flat (`presence`, `paused`,
  `paused_until`, `huddling`, `status_text`, `status_until`) and `mark` ("active", "away",
  "active-paused", "away-paused", "huddle", ""; huddle wins, then the pause), `status_emoji` (a
  character to draw, "" for none or a custom one) and `status_emoji_file` (a custom one's
  picture, ""); a status or pause past its until shows nothing. No mark on channel rows. State
  `inbox.chat/SVC/CHAT` (that app) always has `mark`, `status_emoji`, `status_emoji_file`,
  `status_line` ("In a huddle · Out sick until 15:00 · Notifications paused until tomorrow
  09:00", the parts there are; times as "15:00", "tomorrow 09:00", "Friday 09:00", "3 Dec"; ""
  for none: the head's line when nobody types). State `inbox.chat_marks/SVC/CHAT {marks:
  {PERSON: {mark, status_emoji, status_emoji_file}}}`: the members of the last
  `inbox.chat_info` of that chat (the first 100), live; follow it only while the details pane
  shows, since its people are watched only while it is followed. `inbox.chat_info`'s `members`
  also carry `mark`, `status_emoji`, `status_emoji_file` as known then. Rows and states are
  published again when a shown status or pause runs out. Message rows with a `sender_emoji` have it as the character to draw ("" for a custom one)
  and `sender_emoji_file`; `org` comes as the daemon says. Whose availability is fetched: Watch
  (people) 1 s after the people on screen change (one-to-one chats' people in followed lists and
  conversations, the members in a followed `inbox.chat_marks`), `Watch([])` once none;
  the `Availability` signal updates rows and states in place (Watch, then Availability() for
  the people newly watched, in that order). Your own: state `inbox.me/SVC
  {mark, presence, away_by_hand, emoji, emoji_file, text, until, until_line ("until 15:00", ""),
  paused_until, paused_line ("Paused until 18:00", ""), name, picture, choices: [{emoji,
  emoji_file, text, clear, seconds, ends}], clear_after: [{name, seconds, ends}]}`: `emoji` is
  what `set_status` takes back (a character or ":name:"), draw `emoji_file` when it is set;
  `clear_after` is Never, 30 min, 1 h, 4 h, Today, This week; `ends` is "today" (Today, and a
  choice that clears "Today") or "week" (This week), else "". Republished every minute while
  followed; StatusChoices is asked as it is followed. The you row
  `{id: "#me", type: "me", service, ...the same fields but choices and clear_after}` is first in
  `inbox.chats/SVC[/LIMIT[/folder/N]]` of such an app (not All, For you, the peek, a search, a
  find or the archive). Commands (acting): `inbox.set_presence {service, away, all}`,
  `inbox.pause {service, minutes, all}` (0 resumes), `inbox.set_status {service, emoji, text,
  seconds, ends, all}` (send the pill's or choice's `seconds` and `ends`: `ends` "today"/"week"
  is worked out as the command comes, else seconds from now, 0 never clears) -> `{result}`; `all` does it on every
  connected account of such apps; `unavailable` "WhatsApp can't" without `all` for another app.
  The DND ask, for an app with `pauses`: state `inbox.pause_ask {asking, where: "center"|
  "toast"|"", workspaces: [{service, title, picture}]}`, asking as DND turns on (`notify.dnd`
  with `from: "center"` from the center's button: `where` "center", shown under it; anything
  else: "toast", core's critical note "Also pause Slack notifications?" with the workspaces'
  titles as lines and actions Pause Slack too / Not now / Remember my choice) for the connected
  accounts with no remembered answer; remembered "pause" ones are paused without asking.
  `inbox.pause_answer {answers: [{service, pause}], remember}` -> `{}` (`not_found` when nothing
  is asked; answers it, remember keeps each in `~/.local/state/mars/inbox.json`
  `pause_with_dnd`, a dev core in memory and it pauses nothing). A pause is 24 h, renewed by
  the clock 12 h before it ends while DND stays on (looked at again as an account comes back);
  DND off resumes only pauses core made that weren't changed in Slack meanwhile (kept in
  inbox.json `paused_for_dnd`, so a restart still undoes them), and takes the ask and its note
  away. `inbox.pause_toast` is the toast's answer, from notify only. Gate reads: Availability, StatusChoices, EmojiFile; Watch, SetPresence,
  PauseNotifications, SetStatus act.
- **As built (milestone 3, 2026-11-19):** additions only. Threads in All: the Threads, Activity
  and Scheduled chats (kinds "threads", "activity", "scheduled") are never listed beyond their
  account. A chat whose dict has `replies_unread` > 0 (the daemon's unread replies in followed
  threads, with `replies_ts`, `replies_line`, `replies_parent`) is listed in `inbox.chats/all`,
  `/you` and `/peek` whatever its kind and is "for you" (`for_you` true in every view); in those
  three its `count` is unread + replies_unread and it sorts by max(ts, replies_ts), and when
  replies_ts > ts its row has `thread_line` (`replies_line` as plain text) and `opens {chat,
  parent: replies_parent, message: ""}`; in the account's own view the row is as before. Order:
  `~/.local/state/mars/inbox.json` `order` (service names; a dev core keeps it in memory);
  `inbox.order {services}` -> `{}` (`bad_request` without `services`) puts those first, the
  ones it leaves out keep their old order after them; accounts never ordered come last, by
  name. `inbox.overview.views` (and so All's filter), `inbox.accounts.accounts`,
  `inbox.services`, the bar's tooltip, `inbox.recent` and `status_services` follow it. Each
  view line has `key` ("`" For you, "1" All, "2".."9" the connected accounts in order, "" past
  the ninth line) and `creates: [{label, action}]` (Gmail: New mail `new_mail`; Slack: New
  channel `new_channel`, Browse channels `browse`; [] for the rest, For you and All); `finds` is
  true for Gmail and Slack (`/find/Q` is FindChats). Accounts rows have the same `key`. Telegram
  has the status strip (`status_services`); `inbox.status` rows of yours carry `text_posts`
  (WhatsApp true, Telegram false: hide "Text"), and view lines carry the app's `status_text`. Slack: `inbox.browse {service, query}` ->
  `{rows: [{chat, name, about, members_line ("42 members", "1 member", ""), private}]}` (Browse,
  at most 100; a read a dev core answers); acting: `inbox.join {service, chat}` (Join),
  `inbox.create_channel {service, name, private, about}` -> `{chat}` (CreateChannel;
  `bad_request` without a name), `inbox.topic {service, chat, name, topic}` (DescribeGroup),
  `inbox.schedule {service, chat, parent?, text, mentions?, at}` -> `{id}` (ScheduleSend; `at`
  unix s, `bad_request` unless it is to come), `inbox.reschedule {service, id, at}`
  (Reschedule; `at` 0 or past sends it now), `inbox.huddle {service, chat}` -> `{link}`
  (HuddleLink, then `spawn.open`), each -> `{result}` unless named. `inbox.chat/SVC/CHAT` has
  `huddle` (follows ChatChanged; rows carry the chat's own `huddle`) and `schedules` (the app can
  schedule: Slack). Edit and Delete with chat
  `~scheduled` act on a scheduled message as the daemon does. Rows of a listed-elsewhere conversation with `scheduled` have `goes`
  ("Sends today at 18:00", "Sends tomorrow at 09:00", "Sends Friday at 09:00", "Sends 3 Dec at
  09:00"; a time already gone by a day or more says its date). Gate: Browse reads; Join, CreateChannel, DescribeGroup, ScheduleSend, Reschedule,
  HuddleLink act.

### 3.25 `setup`
- State `setup {state: "idle"|"running"|"paused"|"done"|"problems", title, text, clock: s,
  started: ts, dismissed: b}` (new run when EPOCH differs by > 0.5 s; clock refreshed 1 s while
  running and shown). Commands `setup.dismiss`. On `done|problems` with `dismissed`: notification
  "Setup applied" / "Setup applied, with problems" (today's texts).
- The state now survives a ui restart in the middle of setup.sh (an improvement; parity otherwise).

### 3.26 Command lines (ctl)
`mars-core-ctl` (Rust, std only, fast start): `sub TOPIC…` (prints JSON lines), `call CMD [k=v…|JSON]`,
`snap TOPIC`, `topics`, plus the old command lines as subcommands so the shims become one line each:
`mars-vpn up|down|toggle|import|remove|killswitch|auto|trust|untrust|status`,
`mars-power mode|limit|full-once`, `mars-media play-pause|next|previous`, `ring ID`, `snooze KIND
LABEL`, `emoji build-data FILE|update-kitchen`. `mars-shell-send` (C) stays for the front door.

### 3.27 Where every item of system.md lands

| system.md item | lands in |
|---|---|
| 1 map: mars-shell host | core (logic) + ui (views) |
| 2 `mars-shell.service` | `mars-core.service` + `mars-core.socket` + `mars-ui.service` |
| 2 `mars-power-daemon` | `power` |
| 2 `mars-vpn-daemon` | `vpn` |
| 2 `mars-kbd-backlight-hotkey`, `mars-fn-keys` | `hwkeys` |
| 2 `mars-dictate.service` | stays outside (Python ML, by decision); shell side in `dictate` |
| 2 `mars-inbox@` | stays separate; bridged by `inbox` |
| 2 `mars-lockcanvas.path/.service` | retired with hyprlock at the locker switch-over |
| 2 `mars-overview --daemon`, `mars-caret`, `mars-clamshell watch` | stay outside (6) |
| 2 hypridle, `mars-nightlight --daemon`, swaybg, cliphist watcher, systemd-inhibit | stay outside (system packages, config) |
| 2 transient `mars-timer-*` | `launcher` (ExecStart changes) |
| 3 wrapper `mars-shell`, shims | front door + ctl; shims become one-liners |
| 3 `mars-dictate`, `mars-overview` scripts | stay outside |
| 3 `mars-screen-lock` | retired with hyprlock (the locker's launcher replaces it) |
| 3 `mars-sleep`, `mars-idle-dim` | stay (scripts); `session` calls `mars-sleep` |
| 3 `mars-idle-sleep` | stays; its pidfile check changes (Q11) |
| 3 `mars-toggle-camera|nightlight|kbd-backlight|touchpad|workspace-gaps|screen-record`, `mars-screenshot`, `mars-theme` | stay (scripts); their `mars-osd` and `send bar recording` reach core unchanged |
| 3 `mars-update`, `mars-sleep-log`, `mars-power-bench`, `mars-restart-app`, git helpers | stay outside (not shell) |
| 4 all root files | stay as they are (6); modules list what they use |
| 5 mars-inbox, mars-dictate, mars-lockcanvas, mars-overview, mars-caret, mars-press | see above and 6 |
| 6 bar rows | `hypr`, `wifi`, `bluetooth`, `vpn`, `power`, `audio`, `media`, `session`, `gesture`, `claude`, `inbox`, `record`; clicks are ui |
| 6 launcher, session, power, osd, sound, media, notifications, polkit, wifi, bluetooth, vpn, clipboard, emoji, calendar, claude, dictate, inbox, setup | the module of the same name (3.4-3.25) |
| 6 host/shared: colours, Hyprland sockets, watchdog, `login1.SetBrightness`, app scopes | `theme`, `hypr`, `core`, `display`, `core.spawn` |
| 7 lock screen: canvas server | retired; the locker subscribes to `media.*`, `claude.summary`, `theme` |
| 7 claude-busy label | `claude.summary.busy_text` (file kept for `mars-idle-sleep`) |
| 8 packaging | section 8 and the switch-over notes |
| 9.1-9.14 | 3.4, 3.5, 3.6, 3.8, 3.9+3.10+3.11, 3.14, 3.15, 3.7, 3.13, 3.18, 3.19, 3.20-3.22+3.1+3.2+3.3+3.16+3.17, 3.24, 2.10 |

---------------------------------------------------------------------------------------------------

## 4. What stays in the ui

### 4.1 By design
- All drawing, layout, layer-shell surfaces, per-monitor bars, frost, glass, blur, shadows.
- All motion: springs, Presence, Grow, Glide, marquees, Clawd poses, the OSD pill's art and touch
  (drag, scroll, rubber band), the dictation pill's bars and ripple, the wave's easing and hills,
  the media backdrop, the lock-screen Now Bar's springs (in the locker).
- Hit testing, focus, keyboard navigation inside panels, pages, scroll positions, selection,
  hover, tooltips' display, detach of the media card, `panel_at` / `icon_span`, click-outside.
- Timers that only change what is on screen: the OSD's 1.5 s hold, captions fading, toast reflow
  animation (not toast expiry), "show 'Its window wasn't found' for 2.5 s" is core's text but the
  fade is ui's.
- The bar clock (local time, `%a %-d %b`, `%H:%M`, next-minute timer, resync on `session.resumed`)
  and numbers drawn while dragging (seek times, percentages).
- Things that need the ui's Wayland connection: xdg-activation tokens (passed to `notify.invoke`,
  `spawn.*`), reading the clipboard (calendar prefill, inbox paste), drag and drop, file chooser
  dialogs (portal; paths go to core), the icon theme, fonts.
- Media decoding for display: images, animated stickers, voice and video playback, call video from
  the pipes.

### 4.2 The rule for borderline cases
Put it in **core** if any of these is true:
1. It must still happen with no ui (a timer rings, a toast expires and closes a transient note).
2. Another program can observe the outcome (D-Bus signals and replies, files, processes,
   hardware, the network).
3. It interprets system data: error codes to words, device kinds, sort orders by signal or recency,
   text that depends on system state or the clock.
4. Both toolkits would otherwise need the same non-trivial rule (ranking, frecency, time parsing).

Keep it in the **ui** if it is about pixels, time on screen, input gestures, or a toolkit service
that needs a Wayland surface. A plain case-insensitive substring filter over text core supplied
(clipboard `haystack`, VPN places `search`) may stay in the ui.

When unsure: core. Moving code from core to the ui later is cheaper than keeping it twice.

---------------------------------------------------------------------------------------------------

## 5. Process model of core

### 5.1 Runtime
**tokio, `current_thread` runtime, plus tokio's blocking pool and two dedicated threads.**
- Idle: tokio blocks in `epoll_wait` with no timer armed, so an idle core does not wake. The
  blocking pool's threads exit after 10 s idle. Expected wake-ups: the watchdog (every 7.5 s) and
  the modules' own timers (M4 checks it).
- Memory: one runtime thread; no per-module threads.
- Fits the needs: zbus 5 runs on tokio (feature `tokio`, as in mars-inbox), child processes
  (`tokio::process`), inotify / netlink / pidfd / evdev / acpid fds through `AsyncFd`, timers.
- Dedicated threads only for libraries with their own loop: libinput (`gesture`), and a GLib thread
  if WirePlumber and `libpolkit-agent-1` are used through their C libraries (Q4). **As built:** the
  libinput thread (dlopen, poll without a timeout); no GLib thread (audio is pure Rust; polkit
  is not built).
- Rejected: a smaller executor (zbus's default async-io) because mars-inbox already settled on tokio
  and two runtimes in one binary cost more; threads per module (Python-style) because agents hold
  D-Bus replies for minutes and cancellation through threads is hard.
- Why one thread: deterministic order inside core, less memory, simpler debugging. zbus already
  requires `Send` futures, so switching to `multi_thread` with 2 workers is a one-line change if the
  stall detector (5.3) ever reports real stalls.

### 5.2 Crates (short; versions are the ones in `src/mars-inbox/Cargo.lock` where it has them)
- `tokio` 1 (lock: 1.54.1): rt, net, time, process, signal, io-util, sync, macros, fs.
- `zbus` 5 (5.19.0), `default-features = false`, `features = ["tokio"]`.
- `serde` 1 (1.0.229) with derive, `serde_json` 1 (1.0.154).
- `anyhow` 1, `log` 0.4 (0.4.35), `env_logger` 0.11 (0.11.11).
- `rustix` 1 (1.1.6): inotify, pidfd, netlink socket, prctl, flock (instead of `nix` and `notify`).
- `ureq` 3 (3.5.2) with rustls, run in the blocking pool with timeouts.
- `regex` 1 (1.13.1): the Python regexes (titles, codes, steps) ported as they are.
- `sha1` 0.10 (0.10.7), `sha2` 0.11 (0.11.1): cache keys as today.
- `jiff` 0.2 (0.2.43) or `chrono` 0.4 (0.4.45) for local time; pick the one the iCal choice needs.
- Not in the inbox lock; pin a version only after checking crates.io at first build: `image` (png,
  jpeg, webp only), `glib` (if Q4 picks the C libraries), `pipewire` (if not), an iCal parser and an
  RRULE crate, `unicode_names2` (symbols), `num-bigint` (the calculator's big integers).
- No crate for sd_notify, socket activation (`LISTEN_FDS`), libinput (a few `extern "C"`), evdev
  (raw `input_event` reads), QR (keeps `qrencode`).
- **As built:** `sha1` 0.11.0 and `sha2` 0.11.1 (both in the inbox's lock), `jiff` (not chrono),
  `num-bigint` 0.5.1 with `num-integer`/`num-traits`, `futures-util`; `ureq` decided but not added
  (no live fetching yet); no `image` (ffmpeg, rsvg-convert), no iCal or RRULE crate (an own port),
  no `pipewire`/`glib`, no `unicode_names2` (Python's tables as data files).
  The build tree is `~/.cache/mars/core-target` (release only).
- Layout: a Cargo workspace `core/` with `proto` (topic types, framing, a client), `daemon`
  (`mars-core`), `ctl` (`mars-core-ctl`). A Rust ui would depend on `proto`.
- Build dir: share `~/.cache/mars/inbox-target` (or one `~/.cache/mars/rust-target` for both) so
  tokio, zbus and serde are built once. The disk is 95 % full: check the target size after the
  first build.

### 5.3 Module isolation
- Each module is a task run by a supervisor: `run(ctx) -> Result`. A panic (release keeps
  `panic = "unwind"`) or an error ends that task only; the supervisor logs it, sets
  `core.modules[id].status = "restarting"`, drops what the module owned (its bus connection, so its
  names and agents go; its children, which have `PR_SET_PDEATHSIG`), and restarts it after 1 s,
  doubling to 60 s. Its topics get a fresh snapshot with `ready: false` meanwhile.
- Modules never call each other directly while holding their own loop: they read other modules'
  state from the hub (a cached value, never blocking) and send commands through the hub; waiting for
  another module's reply happens in a spawned sub-task, so no cycle can deadlock.
- A hang in an `.await` (a lyrics fetch with no answer) is just a pending future: other modules run
  on. All network and subprocess calls have timeouts anyway.
- **No blocking calls on the loop thread.** Sysfs battery reads, file parsing over ~1 ms (iCal,
  the Kitchen list, lyric matching, image decode, thumbnails) go to the blocking pool.
- Stall detector: every module poll is wrapped to store (module id, start time) in atomics; a small
  thread that wakes with the watchdog cadence logs "module X has held the loop for N ms" when a poll
  runs longer than 1 s. The systemd watchdog (15 s, ping from the loop) restarts core on a real hang.
- Per-module D-Bus connections for modules that own names or export objects (`notify`, `polkit`,
  `wifi`, `bluetooth`), so a module restart cleanly drops its names and agents. Plain proxies share
  one connection per bus.

### 5.4 Secrets
- Passwords, passphrases and PINs pass through core memory only: from `prompt.answer` (or
  `wifi.join_hidden`) to the helper or the D-Bus reply. Never in a topic, a reply, or a log line.
  The command logger redacts `prompt.answer`, `wifi.join_hidden.password`, `hotspot.set.password`,
  `inbox.call_method` args of `Password`.
- Written to disk only where today's code does: `hotspot.json` (0600), the VPN import work dir in
  tmpfs (0700, removed after), the calendars file (0600). The calendar URLs never leave core.
- The hotspot password is in the `hotspot` topic because the panel shows it (as today).
- Same-uid processes are trusted, as on the session bus; the socket's 0700 dir and the uid check
  keep other users out. Optional hygiene: check `/proc/PID/exe` of a client claiming role `ui`.

### 5.5 Logging
- stderr to the journal (`journalctl --user -u mars-core`), `env_logger`, filter
  `MARS_CORE_LOG` (default `info`). Targets per module (`mars_core::wifi`). Repeated errors are
  rate-limited ("iwd isn't running" once until it changes). Notification bodies, messages and
  clipboard contents are never logged above `debug`.
- `core.modules` shows status and the last error to the ui and to `mars-core-ctl snap core.modules`.

### 5.6 Units and children
- `mars-core.socket`: `ListenStream=%t/mars/core.sock` (`FileDescriptorName=core`),
  `ListenDatagram=%t/mars-shell.sock` (`front`), `SocketMode=0600`, `DirectoryMode=0700`.
- `mars-core.service`: `Type=notify`, `WatchdogSec=15`, `Restart=always`, `RestartSec=1`,
  `KillMode=process` (so `wl-copy`, apps and `systemd-run` children are not killed; core's own
  long-lived children die with it through `PR_SET_PDEATHSIG`), `PartOf=graphical-session.target`.
  It needs the session environment (WAYLAND_DISPLAY, HYPRLAND_INSTANCE_SIGNATURE) for its children
  only; core itself never connects to Wayland.
- `mars-ui.service`: `Restart=on-failure`, `RestartPreventExitStatus=3`, `After=mars-core.socket`.
- D-Bus activation for `org.freedesktop.Notifications` points at `mars-core.service`.

---------------------------------------------------------------------------------------------------

## 6. The existing separate daemons

| daemon | decision | reason |
|---|---|---|
| `mars-power-daemon` (Python) | fold into `power` | It is system logic and Python is going. It was separate so it would not depend on the UI; core does not depend on the UI either. It shares `system.py` with the panel and the bar today, which becomes one module |
| `mars-vpn-daemon` (Python) | fold into `vpn` | Same reasons. The kill switch itself is an nft table owned by root, so it stays up through a core restart; only reconnect monitoring pauses for ~1 s. The panel, CLI and daemon stop being three copies of one state machine with SIGUSR1 between them |
| `mars-kbd-backlight-hotkey`, `mars-fn-keys` (Python) | fold into `hwkeys` | 95 lines, two fewer services, no Python |
| root helpers (`vpn-helper`, `vpn-killswitch`, `hotspot`, `galaxybook`, `sleep-hook`, `wifi-power-save`, udev rules) | keep as they are | They are the privilege boundary, already small, already reviewed, run as root with `python3 -I`. Porting them adds risk and no benefit to the shell. Core talks to them exactly as today (systemctl via polkit rules, pkexec, files in `/run` and `/var/lib`) |
| `mars-inbox@SERVICE` (Rust) | keep separate; core bridges | They carry unofficial client libraries, network sessions, `MemoryMax=256M`, exit codes 3/4 and one process per account; a panic there must not touch notifications or the polkit agent. Folding them in loses that. "Same protocol" would mean rewriting a working interface now; it can come later (each daemon could connect to core as a provider). The bridge keeps the ui on one protocol |
| `mars-dictate` (Python ML) | stays; core is its shell-side peer | By decision. Its datagrams to `mars-shell.sock` reach core unchanged; core answers its `hear` protocol for lyric auto-sync |
| mars-overview, mars-caret, mars-clamshell | stay outside | Not part of this rewrite (README: "Not moving"); mars-caret is C and core uses its socket and plugin; mars-clamshell could become part of `display` later, but it works and has no UI |

---------------------------------------------------------------------------------------------------

## 7. Testing for parity

There are no tests today, so parity is shown three ways: goldens from the Python code itself,
scenario tests against fakes, and side-by-side checks on the live machine. A module counts as ported
when all three pass and its parity checklist rows are ticked.

### 7.1 Goldens from Python (pure logic)
Many Python files are GTK-free and importable (`system.py`, `model.py`, `when.py`, `calc.py`,
`results.py`, `things.py`, `lyrics.py`, `sponsorblock.py`, `steps.py`, `sessions.py` helpers,
`hotspot.py`, `files.py` naming, `places.py`, `iwd.py` formatters, `look.py` code finder,
`emoji/data.py`). A script per area (run with `python3 -I`, `PYTHONPATH=src/mars-legacy`) feeds a
corpus of inputs and writes `goldens/<area>.jsonl` (input, output). The Rust unit tests read the same
files. Corpora: hand-picked edge cases from the parity "Edge cases" sections plus random inputs
(timers: 2,000 phrases; calculator: 2,000 expressions including the guards; launcher ranking:
200 queries against a frozen app list; notifications: every hint combination; lyrics cleanup: the
titles in the lyrics cache on this machine; battery text: recorded uevent snapshots; Claude:
recorded session files and transcripts).

### 7.2 Scenario tests with fakes (stateful behaviour)
`core/tests/harness` starts `mars-core --profile test --dir TMP` with:
- a private session bus and a private system bus (`dbus-daemon --session --address=…`, passed as
  `DBUS_SESSION_BUS_ADDRESS` and `DBUS_SYSTEM_BUS_ADDRESS`);
- fake services written like `src/mars-legacy/dev/fake_inbox.py` (Python + Gio): iwd (objects,
  agent calls, signal-level calls), BlueZ (adapter, devices, agent), MPRIS players, polkitd's
  authority (register agent, call `BeginAuthentication`), logind (`PrepareForSleep`,
  `SetBrightness`), the inbox (`fake_inbox.py` as is);
- a fake sysfs root (`MARS_SYSROOT`) with recorded battery, platform profile, backlight, LED, RAPL
  and typec trees, and a writable copy to see what core wrote;
- fake commands first on PATH (`systemctl`, `systemd-run`, `wg`, `ip`, `resolvectl`, `pkexec`,
  `cliphist`, `wl-copy`, `wtype`, `qalc`, `cava`, `pw-record`, `pw-play`, `qrencode`, `ffmpeg`,
  `journalctl`, `ping`) that log their argv and print canned output;
- an HTTP replay directory (`MARS_CORE_HTTP_REPLAY`) with recorded LRCLIB, NetEase, SponsorBlock,
  dictionary, translation, exit-IP, Mullvad relay and iCal answers;
- a fake Hyprland socket pair that replays recorded `j/` answers and socket2 event scripts;
- a fake acpid socket and a fake `mars-dictate.sock`.
A test drives inputs and asserts the protocol output (snapshots, patches, events, replies) and the
side effects (argv logs, files, D-Bus calls). Timing-heavy logic (VPN stall/backoff, power ticks,
toast expiry, Claude grace) is tested in-process with tokio's paused clock.

The same scenarios run against the Python code where it has a seam: the VPN and power daemons are
plain Python (run them under the same fake PATH and sysroot with their constants pointed at the
temp dirs) and the notification server can be driven on the private bus by the dev host. The two
runs' side-effect logs are compared line by line.

### 7.3 Side by side on the live machine (read-only)
A dev core in observe mode runs beside the live Python shell. A comparer samples both every few
seconds and on events: core through `mars-core-ctl snap`, Python through small "reference probe"
scripts that import the GTK-free Python feeds (`bar/sources.py`, `shared/audio.py`,
`media/players.py`, `power/system.py`, `claude/sessions.py`) in a GLib loop and print the same
fields as JSON. Differences are logged with both values. This covers what fakes cannot (real iwd,
real players, real battery), without acting on anything.

### 7.4 From the shell
```
nc -U $XDG_RUNTIME_DIR/mars/core.sock          # then type:
{"t":"hello","proto":1,"role":"ctl"}
{"t":"sub","topics":["audio","notify.list"]}
{"t":"cmd","id":"1","do":"audio.nudge","args":{"kind":"sink","by":0.05}}

mars-core-ctl sub media.now | jq .
mars-core-ctl call notify.dnd on=true
```

### 7.5 Protocol conformance (night one)
Rust integration tests against a test-profile core: snapshot then ordered patches; `seq` without
gaps; list ops applied by a model equal the published list (fuzzed: random list edits); effects
before reply; fire-and-forget latest-wins; back-pressure (a client that stops reading gets fresh
snapshots, then `bye lagging`); `bye proto`; reconnect resubscribe; a panicking test module restarts
while others keep publishing; one ui at a time; prompts survive a ui reconnect.

---------------------------------------------------------------------------------------------------

## 8. Order of work

### 8.1 A dev core next to the live shell
`mars-core --profile dev` (or `MARS_CORE_PROFILE=dev`):
- everything under `$XDG_RUNTIME_DIR/mars-dev/` (`core.sock`, `front.sock`, pictures, pidfile);
  `XDG_STATE_HOME` and `XDG_CACHE_HOME` pointed at a scratch copy of today's files;
- **claims nothing**: no `org.freedesktop.Notifications` (`notify` serves
  `org.mars.DevNotifications` instead, for tests with `gdbus call --dest`), no polkit agent, no iwd
  agent or signal-level agent, no BlueZ agent, no discovery, no front door at the live path, no
  `claude-busy`/`sleep-due` writes (`mars-idle-sleep` reads them), no D-Bus activation;
- **observe mode** by default: modules read and publish but answer every command that would change
  the system with `err denied` (sysfs writes, EPP boost, systemctl, systemd-run, launching, typing,
  pasting, volume, Hyprland dispatches). `--allow audio,launcher` lifts it per module when the user
  is there;
- the inbox bridge shows the Demo daemon and calls only read-only methods on real accounts (the
  `READ_ONLY` list of `dev/devhost.py`). **As built:** the read side calls none of those either,
  only Properties.GetAll; and a dev or test core's XDG_STATE_HOME and XDG_CACHE_HOME are its own
  scratch dirs, a reader of the user's files (cliphist, the calendars' cache, vpn.json) asks for
  the user's through `options::user_dir`.

### 8.2 Order (lowest risk and best protocol coverage first)
1. Skeleton + `theme` (state topic, inotify) + `hypr` read-only (state and list topics from an event
   stream) + `claude` read-only (list topic, inotify, pidfd).
2. `notify` on `org.mars.DevNotifications` (a D-Bus server, list topics, toasts timing, commands,
   events, internal API): the whole protocol end to end, testable with `notify-send` pointed at the
   dev name, nothing live touched.
3. `launcher` (pure logic + goldens; the typing hot path), `power` read-only, `media` read-only
   (players, lyrics with replay), `record`, `setup`, `dictate` files.
4. `wifi`, `bluetooth`, `audio`, `display` read-only; then `clipboard`, `emoji`, `calendar`.
5. Acting modules with the user present (8.3): `osd` + `audio` + `display`, `session`, `hwkeys`,
   `vpn`, `hotspot`, `power` writes, `inbox` bridge.
6. `polkit` last, with the user at the keyboard.

### 8.3 Needs the user present
Never unattended: **anything with PAM** (`polkit`, VPN import/remove through pkexec, setup's root
step). A cancelled or failed conversation counts toward faillock; three lock the account for 10 min,
the screen lock included. Also with the user present and a 10 s warning before anything disruptive:
Wi-Fi power/join/forget (network drops), Bluetooth pairing and power, VPN connect and kill switch,
the hotspot (root daemon, takes the Wi-Fi channel), power writes (they fight the live Python power
daemon until switch-over), session actions, volume and brightness (audible, visible), clipboard
paste and emoji typing (they type into the focused window), launcher activation (launches apps),
dictation (microphone), inbox actions on real accounts (they send real messages; use the Demo daemon),
taking over `org.freedesktop.Notifications`.

### 8.4 The first night's skeleton
- `core/` workspace: `proto`, `daemon`, `ctl`; `README.md` with the nc recipe.
- Hub: topics of all four kinds, merge-patch and keyed list diff, `seq`, catalog; per-client writer
  with the 4 MiB / 32 MiB rules; `hello`/`welcome`/`bye`; `sub`/`unsub`/`resync`; `cmd`/`ok`/`err`
  with ids, fire-and-forget latest-wins, effects-before-reply; `ev` channels; roles and
  one-ui-at-a-time; `ui.shown`; the `prompts` topic with a fake prompt kind for tests.
- Supervisor with restart backoff, `core.modules`, stall detector, sd_notify, `LISTEN_FDS`
  (optional at first), profiles `dev` and `test`, observe mode, redacting command logger.
- Front door at `mars-dev/front.sock` with the word table, routing to stub modules and to `ui.*`
  events.
- Modules `theme`, `hypr` (read-only), `claude` (read-only), `core.ping`.
- `mars-core-ctl sub|snap|call|topics`.
- The conformance tests of 7.5 and one golden suite (Claude `steps`/`state_text`) to prove the
  Python-golden path.
- Measurements M1, M2, M6 with the skeleton; M4 and M5 after a night of idle.

### 8.5 Switch-over notes (later nights, for planning)
A machine that updates by `git pull` builds everything from source through setup.sh. setup.sh must keep the Python shell
running until `mars-core` and the ui are built (first build takes minutes), then in one run: stop
and disable `mars-shell`, `mars-power-daemon`, `mars-vpn-daemon`, `mars-kbd-backlight-hotkey`,
`mars-fn-keys`; enable `mars-core.socket` and `mars-ui`; point the Notifications activation file at
core; re-arm pending `mars-timer-*` units with the new ExecStart; update `mars-idle-sleep`; restart
core before ui on later runs.

---------------------------------------------------------------------------------------------------

## 9. Open questions for the user

1. **Transport.** Own socket with JSON lines (as above), or D-Bus? *Recommend: own socket.* D-Bus
   wins on tooling and introspection; the socket wins on Qt glue, atomic snapshots, coalescing and a
   trivially separate dev instance.
2. **Inbox.** Should the ui reach the inbox daemons only through core (topics + a passthrough), or
   talk D-Bus to them directly? *Recommend: through core.* One protocol in the ui, and the chat
   logic (send matching, unread rules) stays toolkit-free. Cost: one more hop and porting
   `thread.py`'s merging into core.
3. **Folding the Python daemons.** Fold `mars-power-daemon`, `mars-vpn-daemon` and the two hotkey
   services into core? *Recommend: yes* (section 6). **Decided: yes** (power and vpn read sides
   are built in core).
4. **GLib inside core.** Use WirePlumber's and polkit's own C libraries (exact parity with today's
   volumes, defaults and PAM handling; a GLib thread and a few MB in core), or pure Rust (pipewire-rs
   and our own polkit helper protocol; smaller, but parity must be proven against wpctl and against
   polkit's helper changes)? *Recommend: the C libraries, decided by a one-evening spike that
   compares volumes and defaults with wpctl on a fixture list of nodes.* **Decided by the spike:
   pure Rust** (native protocol; same numbers, one thread, ~3 MB).
5. **Polkit with no ui.** Stay registered and cancel before PAM after 10 s (today's behaviour when
   the shell is up), or unregister whenever no ui is connected so a `pkexec` in a terminal can use
   its own text prompt? *Recommend: stay registered.*
6. **Notification history.** Today it is lost when the host restarts. Core restarts are rarer than
   host restarts, but they happen on updates. Keep it lost (strict parity), or keep it in
   `$XDG_RUNTIME_DIR` so it survives a core restart (not a reboot)? *Recommend: runtime dir.*
7. **Socket activation** for core's two sockets? *Recommend: yes* (no lost keys during restarts, no
   start-order problems).
8. **Timers.** Change the transient units' ExecStart from `python3 -m mars_shell.panels.launcher ring
   ID` to `mars-core-ctl ring ID` and re-arm the pending ones at switch-over? *Recommend: yes.*
9. **Calendar recurrences in Rust.** Use Rust iCal/RRULE crates proven by goldens from your real
   calendars, or keep a tiny Python helper for expansion only? *Recommend: Rust with goldens;* fall
   back to the helper only if the goldens show differences we cannot fix. **Decided: Rust, an own
   port** (no crate in the offline registry; the real calendars equal).
10. **Calculator edge cases.** Today's calculator handles integers up to a million bits and prints
    huge ones as mantissa and exponent. Keep that exactly (adds `num-bigint`) or accept 128-bit
    integers and floats? *Recommend: keep it exact.*
11. **Retired files.** Drop `mars-vpn/bar.json`, `mars-vpn/daemon.pid`, the `mars-shell/<panel>.open`
    marks and `mars-shell.pid`; add `mars-core.pid` and change `mars-idle-sleep`'s check to it?
    *Recommend: yes.* Nothing outside the shell reads them except `mars-idle-sleep`.
12. **Strings in core.** Core makes every system- or clock-dependent string (2 above, 3 intro), so a
    later toolkit switch rewrites views only. It means the ui shows text it did not compose. OK?
    *Recommend: yes.*
