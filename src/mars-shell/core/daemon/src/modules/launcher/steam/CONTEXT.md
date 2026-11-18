# launcher/steam

Steam's installed games as launcher rows, read from Steam's own files under
`$XDG_DATA_HOME/Steam` (`~/.local/share/Steam`). Nothing here talks to Steam or the network.

## What is read

- `steamapps/libraryfolders.vdf` names every library folder (`"path"`, two levels down). Each
  has a `steamapps/appmanifest_<appid>.acf` per installed app: `appid`, `name` and `LastPlayed`
  (Unix seconds, `0` when never) at the first level.
- Both are Valve's text KeyValues: quoted keys and values, `{ }` sections, `\"` `\\` `\n` `\t`
  escapes. Steam writes everything quoted, so unquoted tokens and `//` comments aren't read.
- A manifest doesn't say what kind of app it is, and the runtimes Steam installs beside games
  (Proton, the Steam Linux Runtimes, the redistributables) have manifests too. The kind is in
  `appcache/appinfo.vdf`, Steam's binary cache of every app the account knows:
  `appinfo.common.type` (`Game`, `Tool`, `Application`, `Demo`, `Beta`, `Config`, `DLC`,
  `Music`; the case varies) and `appinfo.common.icon`. Rows are the kinds a person starts:
  game, application, demo, beta.
- `appinfo.vdf`, the version read here (magic `0x07564429`, in use since 2024): magic, universe,
  the offset of a key table (a count, then that many NUL-terminated names); then one record per
  app until an app id of 0: app id, size, 60 bytes of state (change number, hashes, token),
  and binary KeyValues whose keys are indices into the table. A value is one type byte, the
  key, then: 0 a section (to byte 8), 1 a NUL-terminated string, 2 3 4 6 four bytes, 7 10 eight.
  Valve has changed this format before (2022, 2024). A file with another magic is not read:
  then every installed app is a row, the runtimes included, until this is taught the new one.
- An app's small icon is `appcache/librarycache/<appid>/<icon>.jpg`, 32 px.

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
