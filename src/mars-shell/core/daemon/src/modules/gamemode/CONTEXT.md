# gamemode

When a game is being played, and the switches for what the shell does then. The contract with
the modules that act on it is INTERFACE 3.1e.

## What counts as a game

The focused window, when Steam started it. A game started from the launcher counts: the
launcher starts it through Steam. Two ways to tell, either is enough:

- The window's class starts with `steam_app_`: what Proton gives every Windows game's windows
  (`steam_app_<appid>`).
- The window's process descends from a Steam launch. Steam starts every game under its
  `reaper` (`.../reaper SteamLaunch AppId=<appid> -- ...`), so an ancestor whose command line
  has the word `SteamLaunch` means Steam started it. That covers native games, and a game
  inside gamescope (the window is gamescope's, and `mars-game` runs under the reaper too).
  Steam's own windows don't descend from a reaper.
- A window's pid comes from Hyprland. For an XWayland window of a program inside a container
  it can be a pid from inside the container; then the ancestry finds nothing, and only the
  class can say it is a game.
- Decided against: the window's content type (`game`), which most games never set; any
  fullscreen window, which is also every video.

The ancestry is read from `/proc` (under `MARS_SYSROOT`) only when the focused window changes,
not on each new title.

## Why followers, not commands

Game mode never writes another module's state: no Do Not Disturb, no power mode remembered, no
sound choice changed. Each module that takes part follows the `gamemode` state and reads one
flag. So there is nothing to restore when the game loses focus, a crash of core in the middle
of a game leaves nothing switched, and a module that restarts reads the flag again.

Do Not Disturb in particular would have shown its pill over the game, saved itself to disk,
and made the inbox ask about pausing chats.

## Keeping the screen awake

A logind idle inhibitor (`Inhibit("idle", ..., "block")`, `util/idle_inhibitor.rs`, shared
with power's Stay Awake), held as the file descriptor logind
hands back and released by closing it; it also goes when core dies. hypridle honours those
("systemd idle inhibit active"), and it stops every listener: dim, lock, screen off, sleep.
A controller's buttons are no activity to the compositor, so without it a game played with one
idles out. Steam's windows had a Hyprland `idle_inhibit` rule before; it covered Steam's own
windows only.

## The picture switches

`upscale`, `render_scale` and `overlay` are kept here and shown in Settings, but core does
nothing with them: `mars-game` (mars/.local/share/mars/bin) reads them when Steam starts a game
whose launch options are `mars-game %command%`, so they take effect at the game's next start.

## How a game reaches the screen

Not core's: a Hyprland window rule (hypr/.config/hypr/windows.lua) makes `steam_app_*` and
`gamescope` windows fully opaque and tags them as games. Opaque lets Hyprland hand their frames
straight to the display (`render:direct_scanout = 2`, games only); the tag switches variable
refresh on (`vrr = 3`), which XWayland games can't ask for. A game inside a nested gamescope
gets variable refresh but never direct scanout: gamescope draws through subsurfaces.

## Every game's launch options

`gamemode.launch_options` puts `mars-game %command%` into the launch options of every installed
game (util/steam's launched apps), or takes it out.

- Launch options are per Steam account, in `userdata/<account id>/config/localconfig.vdf`:
  `UserLocalConfigStore > Software > Valve > Steam > apps > "<appid>" > "LaunchOptions"`. Steam
  matches KeyValues keys without regard to case. An app played once has a block there; one
  never touched may have none, so a block is added for it. Every account's file is changed.
- Steam keeps that file in memory and writes it when it exits, so a change made while it runs
  is lost. So a running Steam (a process whose `comm` is `steam`, under `MARS_SYSROOT`'s
  `/proc`) is closed with `steam -shutdown` first, and started again afterwards, the way the
  launcher starts an app. Nothing is changed while a game runs (a process with `SteamLaunch`
  in its command line), since closing Steam would end it.
- The file is edited in place: only the values and blocks that change are touched, the rest is
  copied byte for byte, escapes are kept as written. Before the first change of a file, a copy
  is kept beside it (`localconfig.vdf.mars-backup`), and never overwritten after.
- A file that doesn't parse stops the change before any file is written.
- Options without `%command%` are arguments Steam appends to the game's command, which is why
  they go after `mars-game %command%`.
- The job runs beside the module's loop (focus changes and other commands go on), one at a time;
  `steam.busy` is up meanwhile, and the reply comes after the recount is published.
