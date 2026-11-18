# launcher/steam

Steam's installed games as launcher rows. Nothing here talks to Steam or the network. Steam's
files (where they are, how they are read, which apps are games) are read by `util/steam`, which
game mode shares: its CONTEXT.md. Rows are the kinds `util/steam` calls launched: game,
application, demo, beta. An app's small icon is `appcache/librarycache/<appid>/<icon>.jpg`
(`<icon>` from `appinfo.vdf`), 32 px.

## Steam's shortcuts

- "Add desktop shortcut" writes `~/.local/share/applications/<name>.desktop` with
  `Exec=steam steam://rungameid/<appid>` and `Icon=steam_icon_<appid>` (PNGs up to 256 px in the
  hicolor theme). Steam never removes one, so an uninstalled game keeps its entry.
- Such an entry is left out of the apps when Steam knows the app (it is in `appinfo.vdf` or
  installed): the library's row stands for an installed game, and an uninstalled one has no
  row. A game's row takes the shortcut's icon when there is one, since it is the sharper.
- A shortcut for a program added to Steam by hand runs a 64-bit id Steam made up, which no
  manifest or `appinfo.vdf` has: it stays an app row.

## Rows

- Enter is `steam steam://rungameid/<appid>`, which also starts Steam when it isn't running.
- A game running through Proton has the window class `steam_app_<appid>`; its row then goes to
  that window, and stands in for the window's own row. A native Linux game's class is its own,
  so it isn't recognised as running: its window row is still there.
- The words "game" and "games" alone list the five played most recently, as "code" lists
  projects. Recency adds to a match's score the way a project's does.
- Not read: a Flatpak Steam's library (`~/.var/app/com.valvesoftware.Steam`), play time (it is
  per account, in `userdata/<id>/config/localconfig.vdf`).
