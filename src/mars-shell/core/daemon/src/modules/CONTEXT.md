# Modules

One folder per larger module (each may have its own CONTEXT.md); the small ones are the files
here. The INTERFACE.md section of each module is in its row of section 3. `core` always runs,
whatever `--modules` says: without it nothing answers `core.ping` or `ui.shown`.

## core (core.rs, INTERFACE 3.0)

`core.ping`, `ui.shown` (only the ui or the locker), `ui.pref.set`, and `prompt.answer` /
`prompt.cancel` (only the ui), which go on to the module that owns the prompt. `ui.prefs` lives
here; the media module keeps its `media.*` keys in `media.json` (media/CONTEXT.md), and
`power.json` is still to come with power.

## theme, wallpaper, settings (theme/, wallpaper/, settings.rs)

The Settings app's core half; theme/ and wallpaper/ have their own CONTEXT.md. `settings` owns
the Settings window's process (`mars-ui --app settings`): it starts it, and while it runs
(core's child, or someone holds the flock on `settings.pid` beside the socket, which finds a
window started before a core restart) it raises or closes it through `settings.events`. The
settings process says hello as `ctl`: a second `ui` would replace the shell's. Opening a window
changes nothing on the system, so a dev core does it too. `settings.open {page}` reaches the
window as the `settings.page` state topic, not an event: a window core is only starting is not
subscribed yet, and events are not replayed. Every open rewrites it (`opens` counts them, so
the same page asked twice still changes the topic).

A tried choice must never outlive the window that made it (theme/CONTEXT.md, "Trying before
saving"). core.service is `KillMode=process`, so a Settings window survives a core restart and
is no longer core's child: the new core finds it by `settings.pid` (held with flock, the pid
inside) and watches it through a pidfd, reverting when it exits. Every place that finds no
Settings process (start, open, toggle, close; a dead child or adopted pid counts as none)
reverts a trial first, and tells `arrangement.revert` and `link.cancel` (a pairing code
open in Settings > Phones & Tablets). The live miss this covers: `make install` restarted core while Settings
was open; the window closed unwatched and its trial stayed in effect.

The window is started as core's child (so the pid stays the `mars-ui` process that `settings.pid`
and the pidfd watch), then moved right away into its own transient scope
`app-mars\x2d<app>-<pid>.scope` in `app.slice` (`settings::watched::Watched::started`, which the
explorer's `files` process goes through too) with `StartTransientUnit` (`util::user_manager`,
shared with the focus module). Without that it would count as mars-core.service's cgroup, and
Activity would bill the window to Mars core. The scope is an app scope like any other: focus
boosts it to 500 while it has focus. A failed move is logged and the window still works. The
scope's weight is left at the default (it ran inside mars-core's 1000 before).

`settings.commands` lists the terminal commands worth learning (the Learn > Commands page). A
command is listed only when its own file says so, so its words live beside it and nothing else
names it:
- A script in `mars/bin` has a line `learn: GROUP: SUMMARY` (in a `#` comment or its docstring),
  and the lines right under it indented by two spaces or more (after the `#`) are its usages:
  `NAME ARGS`, two spaces, then what it does; an indented line not starting with the command's
  name carries on the one above. The block ends at the first line less indented, so a script
  keeps internal subcommands below a line like `# Also:`. Only the first tag in a file counts.
- An alias (`alias NAME=VALUE`) of a tagged script takes the script's row under its own name, and
  its usages may start with either name. Any other alias is listed only with a trailing
  `# learn: GROUP: SUMMARY`, as what it runs.
- Groups keep the order they first appear in: the alias files first, then the scripts by name.

## portal (portal/)

The Settings backend for xdg-desktop-portal that the Python `mars-portal` was, with one job:
making running GTK 4 apps take up new theme colours. GTK 4 reads gtk.css once, at start, and
parses it again (reading the files it `@import`s from disk, so mars-theme's gtk4.css) only when
one of the portal's appearance settings changes. So after the theme applier's mars-theme run (or
a colors.css change from a mars-theme run outside core) `portal.pulse` sends `SettingChanged`
for `org.freedesktop.appearance reduced-motion` = 1 (reduce) and straight back to 0. Not
colour-scheme or contrast: flipping those could show a frame of light or high-contrast styling
in every app that follows them; nothing on screen follows reduced-motion.

- It answers only that key: `ReadAll` (exact namespace names or a prefix ending in `.*`; none
  means everything), `Read`, else `org.freedesktop.portal.Error.NotFound`; property `version` 1.
  `mars/.config/xdg-desktop-portal/hyprland-portals.conf` picks it for Settings and
  `mars/.local/share/xdg-desktop-portal/portals/mars.portal` names it.
- Name: `org.freedesktop.impl.portal.desktop.mars` in the live profile (or with `--allow
  portal`), queued behind an owner still running (the old Python one until setup.sh stops it);
  a dev or test core takes `org.mars.DevPortal` and never touches the live one.
- The D-Bus activation file stays, now starting mars-core.service: xdg-desktop-portal is itself
  D-Bus activated and can come up at login before core owns the name. With the file, its first
  call waits for core instead of failing, which would leave GTK apps without the pulse until
  the portal restarts.

## sounds (sounds/, its own CONTEXT.md, INTERFACE 3.1c)

System sounds: the catalog, the choice, the applied theme folder for GTK, and playback for the
other modules (`sounds.play`). It tells `clicks` which key and click cuts to use.

## fonts (fonts/, its own CONTEXT.md, INTERFACE 3.1f)

The text and coding font for every app: the catalog, the fonts in use in
`~/.local/share/fonts/mars/`, and `[fonts.text]` / `[fonts.code]` in settings.toml, which
mars-theme renders. It reaches the applier as the wallpaper module does, with `theme.apply`.

## camera (camera/, its own CONTEXT.md, INTERFACE 3.1g)

The camera's picture choices (settings.toml `[camera]`, rendered into `camera.conf` for
`mars-camera-stream`) and what the camera is doing, from mars-camera's state file.

## arrangement (arrangement/, its own CONTEXT.md, INTERFACE 3.1h)

Where the screens sit and how each is used (Settings > Arrangement): arrangement.toml, the
monitors.lua it keeps written for login and mars-clamshell, applying through Hyprland's
`eval`, trials, hotplug. `notify` follows its `mirroring`.

## link (link/, its own CONTEXT.md, INTERFACE 3.1j)

Phones and tablets paired with mars-link (Settings > Phones & Tablets): the list, pairing by QR
code with a confirm, forgetting and pinging one, and the sound state of linked devices
(`link.sound`, `link.together`). A client of `org.mars.Link` on the session bus.

## files (files/, its own CONTEXT.md, INTERFACE 3.1l)

Folder listings, places, recents and search for the file picker, its commands (rename, trash,
pin) and the pick sessions the portal's FileChooser starts. Nothing runs while no picker is
open; the portal module translates FileChooser calls into `files.pick`.

## apps (apps.rs, INTERFACE 3.1d)

Options for other programs' look that mars-theme renders (today the browser's `[browser]`
and `[browser.site]` tables). The sites are the repo's `theme/zen-sites` files, the same folder
mars-theme renders from, so a new site needs no change here. Not part of `theme`: they are no scheme choice, are never tried (a write goes to
settings.toml and, while a trial is on, to the trial file too, so the apply that follows reads
it), and a terminal's options belong beside the browser's. It reaches the applier as the
wallpaper module does, with `theme.apply`.

## activity (activity/, its own CONTEXT.md, INTERFACE 3.1m)

What runs and what it costs (Settings > Activity): Mars features from the catalog, apps,
system parts, and the machine's specs, sampled only while `activity` has a subscriber. Switches
features off and on (settings.toml `[features] off`), quits apps, restarts sound and portals.

## gamemode (gamemode/, its own CONTEXT.md, INTERFACE 3.1e)

Says when a game Steam started is the focused window, and keeps the switches for what the
shell then does. It does none of it to another module: `notify`, `clicks` and `power` follow
its state and read one flag each, so nothing has to be put back when the game goes, and a
restart of either side lands right.
It also puts `mars-game` into every Steam game's launch options when asked, closing and
restarting Steam around the edit.

## focus (focus/, its own CONTEXT.md)

A bigger CPU share (systemd `CPUWeight`) for the focused window's app, kept 10 s after it
loses focus; programs of another executable that the app started are moved out to scopes of
their own. It follows `hypr.active`; no topics, no commands.

## record (record.rs, INTERFACE 3.17)

Whether mars-toggle-screen-record is recording and for how long, as the bar's Recording source
(`bar/sources.py`) and its pill (`bar/panel.py` `refresh_recording`) have it: recording means
the pid in `wf-recorder.pid` is alive (`kill(pid, 0)`) and `wf-recorder.start` holds the start
time, both in `MARS_RECORD_DIR` (tests) or `/tmp`. Re-read when the script says so
(`send bar recording`) and every second while it records, which also notices a recorder that
died on its own. A running tick keeps its beat when the script speaks; `beat` is the glyph's dim
half (odd seconds).

- Python's corners, kept: a start time of 0 counts as recording but never ticks (the pill shows
  0:00); pid 0 is the caller's own process group, so it's alive; -1 always includes ourselves.
- Not kept: a start time of nan or ±inf makes Python's tick raise; here it counts as 0 seconds.
  A pid past a C int makes Python raise; here it's not recording.
- `record.toggle` starts the script in its own session, as the bar's `launch()` does; its own
  `send bar recording` brings the change.

## setup (setup.rs, INTERFACE 3.25)

The sheet over the screen while setup.sh (SUPER+SHIFT+R) runs, as `panels/setup.py` keeps it,
with its state in core so it survives a ui restart mid-run. setup.sh drives it through the
front door: `step EPOCH TEXT` (running), `pause EPOCH TEXT` (a password prompt is coming: the
sheet steps aside so the prompt gets the screen and keyboard), `done EPOCH` (a check, then it
goes by itself after 1.3 s), `problems EPOCH` (stays until dismissed), and `open setup`
(wanted back: dismissed cleared, so the end shows on the sheet, not as a notification).

- An EPOCH (`date +%s` of the run) more than 0.5 s from the last one is a new run.
- Dismissing while it runs hides it and the run carries on; the end then comes as a
  notification ("Setup applied", through `notify.post`).
- A run that ends without problems plays `complete` (not in the Python); its "Setup applied"
  note is then posted with `suppress_sound`.
- `sheet` in the topic is whether the sheet is wanted up (Python's show/hide). The clock counts
  each second while it runs with the sheet up. A ui that comes up after the end shows how it
  ended. It is titled from the start, for an `open setup` before any message.
- Python's corners, kept: an unknown verb still resets a new run; a dismissed run's end leaves
  the title and text as they were; `open` on an old run doesn't touch its state. Not kept: an
  EPOCH of nan never starts a run in Python and ±inf makes its clock raise; here a non-finite
  elapsed time shows as 0s.

## spawn (spawn.rs, INTERFACE 3.0)

Starting programs for the ui, which never forks; a module of its own so `--allow spawn` lifts
observe mode for it alone. Every command acts: `denied` in observe mode before anything is
looked up. As `shared/spawn.py`'s `launch()` starts them:

- an app (`app: true`, `spawn.open`, `spawn.app`) runs in a systemd scope of its own that core
  makes (util/app_scope.rs; uwsm-app made it before, and the unit names are still uwsm's:
  `app-<first XDG_CURRENT_DESKTOP>-<entry id or program>-<8 hex>.scope` in `app-graphical.slice`,
  Description "Name - GenericName", SourcePath the entry file), because activity, focus and the
  `app-.scope.d` drop-in read those names. No fallback: no user manager, or a refused scope, is
  `failed` and nothing runs;
- in a session of its own (setsid), stdio on /dev/null, reaped by core, no parent-death signal
  (it outlives core, which runs with KillMode=process);
- without `LD_PRELOAD` and `PYTHONPATH` (host.main() takes them out), without a stale activation
  token (GTK takes `XDG_ACTIVATION_TOKEN` out of the host's environment at start), with the ui's
  token when it gives one;
- a dev or test core's scratch `XDG_STATE_HOME` / `XDG_CACHE_HOME` are given back as the user's
  own, so an app never writes into core's scratch dir;
- in `cwd` when given (absolute, a directory), else `$HOME`: what a user service has, and where
  today's host was started from.

`spawn.cmd {argv, app?, slice?, terminal?, folder?, cwd?, token?}`: `terminal` runs `$TERMINAL`
(default ghostty; set but empty stays empty and fails, as `os.environ.get` does) with `-e argv`
as an app (every terminal launch of today's Python is one); an empty argv opens just the
terminal; `folder` gives `--working-directory`. `slice` (with `app`) names the slice the scope goes in, a name ending `.slice` (autostart's feature daemons: `mars-app -s SLICE --`).
`spawn.app {desktop_id, action?, files?}` runs the entry's Exec line expanded (util/exec_line.rs:
field codes, one start per file for `%f`/`%u`; the entry's `Path` wins over `cwd`, as uwsm's did).
A Terminal=true entry runs inside `$TERMINAL -e`, not inside the terminal's own entry Exec as uwsm
did: ghostty's is `--gtk-single-instance=true`, which hands the command to the running ghostty,
outside the new scope. The launcher still sends Terminal=true entries as `spawn.cmd {terminal}`.
The environment is `child_env()`'s only: uwsm-app ran systemd-run in its caller's environment
(it drops `DESKTOP_ENTRY_*` only from its own daemon's). Each answers once the program has been
exec'd (a missing program is `failed` "NAME: No such file or directory", as `launch()`'s False),
not when it ends. `mars-app` (mars/bin) asks for the same launch from key bindings and scripts.

`spawn.open {uri}` (and `open_as_app`, calendar's and link's) asks `handlers::default_opening`
for the URI's default app (handlers/uri_opener.rs: a file's type, or `x-scheme-handler/SCHEME`)
and starts it as `spawn.app {files: [URI]}`, so a link or file gets the entry's scope and a
launch placeholder. Only without a default it runs `xdg-open URI` as an app, the first one on
PATH outside `~/.local/share/mars/shims` (`util::which_outside`, folders compared canonically):
core's PATH starts with that folder, whose `xdg-open` sends `spawn.open` back here. The shim
strips its own folder from PATH the same way before handing anything over (options, no core,
`not_found`), so neither calls back into the other. Not an absolute `/usr/bin/xdg-open`: tests put
a logging `xdg-open` first on PATH, and an absolute path would run the real one there.
Tests that open a link must give the core empty data dirs (`XDG_DATA_DIRS`, `XDG_DATA_HOME`):
with the user's, `https` resolves to the real browser's entry, which then really starts.

`spawn.adopt {pid, desktop_file}` is for apps GLib starts (GTK apps opening links and files, the
desktop portal's OpenURI, `gio open`). GLib 2.90 makes no scope of its own: it runs
`$GIO_LAUNCH_DESKTOP ARGV...` (stock `/usr/lib/gio-launch-desktop`, which only sets
`GIO_LAUNCHED_DESKTOP_FILE_PID`, points stdout/stderr at the journal, and execs ARGV) with
`GIO_LAUNCHED_DESKTOP_FILE` set, and reports that helper's pid as the app's. So
`src/mars-gio-launch` sends its own pid here and execs the stock helper after the answer: the
pid, environment (activation token, display), passed fds and journal stream stay what GLib
gave, and only the cgroup changes. Starting the argv from core instead would lose all of those
and make GLib see its "app" exit at once. The entry is found by file, not id, because GLib
passes only the path; no entry is `not_found` and the helper goes on unplaced. The process is
followed by pidfd (it stays GLib's child). DBusActivatable entries never reach the helper:
GLib calls `Activate`/`Open` on the bus and the app's D-Bus service starts it.

## launch (launch/, INTERFACE 3.1t)

Which started apps are still waiting for their first window. `spawn` tells it of every desktop
entry it starts (`spawn.app`, `spawn.open` with a default app, and `handlers.open` through
`start_app_with_files`) or adopts (`spawn.adopt`, GLib's launches) and when that process exits (`tell_started`); `hypr` tells it of
`openwindow` and `hyprskeleton>>claimed` lines. Programs started without an entry (`spawn.cmd`,
`spawn.open` falling back to xdg-open, terminal launches) are not tracked: there is no name, icon
or class to show.

- Other launchers (`launched_elsewhere.rs`): core subscribes to the user manager's signals
  (`Subscribe`; systemd sends `UnitNew` only to subscribers) and reads `UnitNew`, `JobRemoved`
  and `UnitRemoved` in one ordered stream. A new `.scope` named by the XDG app-unit convention
  (`app_scope::desktop_id_of_unit`: `app-[LAUNCHER-]ID(-|@)RANDOM.scope`, the ID escaped, so
  exactly one or two dash-separated parts before RANDOM; the same split xdg-desktop-portal uses
  to find an app id) waits for its start job; when that is `done` and the entry is installed,
  the scope's first process (`GetUnitProcesses`) is followed through a pidfd for its exit.
  Units core starts itself are noted before `StartTransientUnit` (user_manager.rs
  `UNITS_MADE_HERE`, taken out by their `UnitNew`), so spawn's own launches never count twice.
  Seen on this machine: ghostty's `app-ghostty-transient-PID.scope` per terminal (entry
  `transient` doesn't exist, ignored), VS Code's nested `app-ID-PID-work-PID.scope` (too many
  parts), flatpak's `app-flatpak-ID-PID.scope` follows the convention. GLib 2.90 makes no scope
  at all (libgio has no StartTransientUnit): an app a GTK app or the portal's OpenURI starts stays
  in the caller's or xdg-desktop-portal.service's cgroup and is not seen here.
- A dev core in observe mode doesn't follow other launchers: it would reserve cards on the live
  plugin.

- A window matches by class: the lowercased `StartupWMClass`, id, id's last dotted part and
  exec basename (also without `-bin`), as `Entry::window_classes` lists them; both `class` and
  `initialClass` of a mapped client count.
- The started process is the app's own (core holds it before exec until its scope exists), so
  its exit is the app's. A single-instance app that hands over to a running copy exits at once (Zen, Ghostty
  with `--gtk-single-instance`); that case never gets a row, because a window of it is open.
  A wrapper that forks and exits would give up after the 2 s grace while the real app is still
  loading.
- The mars-hyprskeleton plugin (`skeleton.rs`): `started()` sends one eval per launch that is
  not `mars` (`hl.plugin.mars_hyprskeleton` checked inside it, `reserve` then `claim_next` with
  the classes as an anchored, case-blind regex: plain `(?i)` does not exist in ECMAScript).
  Success is the answer `ok`; the Lua `error()`s on a missing plugin or a refusal, and then the
  row is never reserved, so no caption or release follows. `Board` returns `Effect`s (caption on
  a phase change, release on removal) and the loop sends them; a claimed row sends nothing (the
  plugin consumed the slot). The eval answer `ok` for success is assumed from `windows.rs`'s
  `dofile` and not yet seen against the real plugin. Names are used as the entry gives them.
- Cancel (`cancelling.rs`): the plugin sends `released` then `cancelled` for a card closed with
  the close-window binding, so the slot is already free when the cancel comes; a release is
  sent only if the row still holds one. `spawn` names the scope before starting the app and
  passes its unit with `launch.started`, so the scope stopped is the one this launch made.
  Every mapped client's pid is checked first (`/proc/PID/cgroup`, a path component equal to the
  unit): a window there means the scope is not only this launch's, and nothing is stopped. When
  the clients can't be read, nothing is stopped either. `NoSuchUnit` (the scope was collected
  after an app handed off and exited) is the normal quiet case.
- `icon_path` repeats the ui's lookup (`ui/src/design/icons.cpp`: the GTK icon theme from
  gtk-4.0/settings.ini, its `Inherits`, hicolor, then pixmaps) so the plugin can load a file;
  change one and change the other.
  Per theme folder the file comes from GTK's `icon-theme.cache` (`launch/theme_cache.rs`, read
  once and kept until the cache's mtime or size changes; checked by two stats per lookup, no
  watcher) when the cache is not older than the theme folder, else from walking the folders.
  Both feed the same `best_of`, so the choice is identical; only size/context folders two deep
  count in either path. Cache flags: svg = 2, png = 4 (xpm = 1). Icons are the only lookup in
  core that reads the cache; `launch/icon_file.rs` is the one resolver.

## lens (lens/, its own CONTEXT.md)

Circle to search: the screen frozen, read, translated and searched; INTERFACE.md has no section,
lens/CONTEXT.md is its interface.

## windows (windows.rs, INTERFACE 3.1i)

Settings > Windows: spacing, focus follows the pointer, the mars-press dent. The choices live in
settings.toml because Hyprland's Lua reads them there at each config load
(hypr/.config/hypr/window-choices.lua, through mars-settings.lua's line reader). To apply a
change core runs that same file again with `eval dofile`, so the Lua is the only place that knows
a spacing's pixels or an option's name; core knows the choice names, and reads the gaps back
from Hyprland for the state. Not part of `hypr`: that module reads Hyprland, this one keeps
saved choices.

## clicks (clicks/, its own CONTEXT.md)

A sound for every key press and pointer button press, told what to play by `sounds`
(`clicks.set`). Off by default, and off costs nothing: no thread, library or device.

## polkit (polkit/, INTERFACE 3.5)

The authentication agent; its own CONTEXT.md.

## test (test.rs, INTERFACE 7.5)

The test profile's modules (`test`, `test2`): one topic of each kind, a family with arguments
(`test.echo/*`), and commands that drive the hub the ways the conformance tests need: publish,
flood (each value differs so every patch carries it), `sleep` (holds the module, so its mailbox
fills, without holding the loop), `block` (holds the loop thread: the stall detector's case),
panic, a prompt of the fake kind `test` ("right" ends it; anything else is a wrong password),
act (observe mode), and `hang` (answered only by `release`, after the 300 ms timeout). `count` is
latest-wins per `target`, as a slider is per control. It registers a quieter for notify:
"[quiet]" in a summary is shown elsewhere, "[maybe]" isn't sure yet.
