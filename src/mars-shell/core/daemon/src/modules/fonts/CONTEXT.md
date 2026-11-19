# fonts (INTERFACE 3.1f)

The text and coding font for every app. Core installs the files and writes `[fonts.text]` /
`[fonts.code]` in settings.toml; mars-theme reads them and writes each app's font config
(fontconfig, gsettings, Ghostty, hyprlock, VS Code).

## Plain fonts, symbols by fallback

Coding fonts are the plain families from `google/fonts` (one variable TTF of ~60-700 KB), not
Nerd Font builds: those only ship as 5-7 MB release archives. Icons come from fontconfig falling
back to `Symbols Nerd Font Mono` / `Symbols Nerd Font` (packages.txt), which the generated
fontconfig file puts after the code family; Ghostty has the symbols built in. The defaults
(Geist, GeistMono Nerd Font) are packages, so they need no download and have no `file`.

## Previews live in the Settings process

The page loads each row's `preview` URL with a QML `FontLoader`: Qt fetches it with no disk
cache and adds it from memory, so it is gone when the Settings window closes. A core-side fetch
would have to write a file somewhere, and nothing but the fonts in use is kept on disk.

## Files

- `~/.local/share/fonts/mars/text/` and `.../code/`: real folders (nothing in the repo provides
  `.local/share/fonts`, so stow never folds it). Each holds only the files of the applied font
  of its kind, under their names in the repo (or the picked file's own name); every other file
  there is deleted after each change. The upright face is the catalog font's first file, or for
  id `"file"` the one file in the folder.
- Downloads land in `.NAME.incoming` files, so half a font never sits under its final name. A
  failed download is deleted; one cut short by a crash is swept by the next change. fontconfig
  (2.18) does scan names starting with a dot: the `fc-scan` check loads the font list, finds the
  folder changed and caches it with the incoming name in it. Until the `fc-cache` at the end, an
  app that starts can get that name.
- raw.githubusercontent.com answers 200 with the target path as text for a git symlink, and a
  wrong path gives a 404 page curl rejects; a file is a font only when its first four bytes are
  an sfnt tag (`00 01 00 00`, `OTTO`, `true`) and `fc-scan` names a family. `fc-scan` prints one
  line per named instance of a variable font, so the format ends in a newline and the first line
  counts.
- settings.toml is the point of no return, as in sounds: before it, a failure deletes the
  incoming files and changes nothing; after it, the files are moved in.
- `fc-cache --force` runs on the mars folder only. Without `--force`, fc-cache keeps a cache
  written in the same second as the folder's last change (it compares whole seconds), and a
  picked file is checked, moved in and refreshed inside one second: the cache kept the incoming
  name for good, and every app started afterwards drew empty boxes for the text font. The
  parent `~/.local/share/fonts` cache goes stale when `mars/` is first made, and fontconfig
  rescans that one folder by its mtime on its own.

## Dev core

A dev core reads the user's settings.toml and font folder to publish the state, and answers
`denied` to `fonts.set` and `fonts.choose`: both change the system.
