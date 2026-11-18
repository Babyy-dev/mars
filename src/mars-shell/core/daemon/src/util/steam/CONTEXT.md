# util/steam

Steam's own files under `$XDG_DATA_HOME/Steam` (`~/.local/share/Steam`), read for the launcher's
game rows and game mode's launch options. Read only; nothing here talks to Steam.

## What is read (installed.rs, key_values.rs, app_info.rs)

- `steamapps/libraryfolders.vdf` names every library folder (`"path"`, two levels down). Each
  has a `steamapps/appmanifest_<appid>.acf` per installed app: `appid`, `name` and `LastPlayed`
  (Unix seconds, `0` when never) at the first level.
- Both are Valve's text KeyValues: quoted keys and values, `{ }` sections, `\"` `\\` `\n` `\t`
  escapes. Steam writes everything quoted, so unquoted tokens and `//` comments aren't read.
- A manifest doesn't say what kind of app it is, and the runtimes Steam installs beside games
  (Proton, the Steam Linux Runtimes, the redistributables) have manifests too. The kind is in
  `appcache/appinfo.vdf`, Steam's binary cache of every app the account knows:
  `appinfo.common.type` (`Game`, `Tool`, `Application`, `Demo`, `Beta`, `Config`, `DLC`,
  `Music`; the case varies) and `appinfo.common.icon`. Launched (`is_launched`) are the kinds a
  person starts: game, application, demo, beta, and an app `appinfo.vdf` doesn't know.
- `appinfo.vdf`, the version read here (magic `0x07564429`, in use since 2024): magic, universe,
  the offset of a key table (a count, then that many NUL-terminated names); then one record per
  app until an app id of 0: app id, size, 60 bytes of state (change number, hashes, token),
  and binary KeyValues whose keys are indices into the table. A value is one type byte, the
  key, then: 0 a section (to byte 8), 1 a NUL-terminated string, 2 3 4 6 four bytes, 7 10 eight.
  Valve has changed this format before (2022, 2024). A file with another magic is not read:
  then every installed app counts as launched, the runtimes included, until this is taught the
  new one.
