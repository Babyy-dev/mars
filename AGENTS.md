# Dotfiles (GNU stow)

Every machine that runs this repo gets each change by **`git pull` + SUPER+SHIFT+R**
(`setup.sh`) and nothing else, so each change must work through that path alone:

- **New package dependency** → add it to `packages.txt`. `root/apply.sh` installs it with
  one password prompt. Never rely on something installed by hand on one machine. AUR packages
  go on an `aur: <pkg>` line: `setup.sh` builds them with makepkg, and `root/apply.sh`
  installs the result in that same prompt. An app people may remove in the Store goes on an
  `optional: <pkg>` (or `optional: aur: <pkg>`) line; the rest show as part of Mars there.
- **New root-owned file** → put it under `root/etc/...` and handle it in `root/apply.sh`
  (both its `check` and `apply` modes).
- **No hardcoded home paths or usernames.** Use `~` or `$HOME` in shell, and
  `os.getenv("HOME")` in Hyprland's Lua.
- **New command people type** (a script in `mars/.local/share/mars/bin`, an alias in
  `aliases.zsh`) → give it a `learn: GROUP: SUMMARY` line and its usage lines, so Settings >
  Commands lists it (format: `src/mars-shell/core/daemon/src/modules/CONTEXT.md`, "settings").
- **Built things** (Hyprland plugins, C helpers) → build them from `setup.sh`, and
  gitignore the outputs. A Hyprland plugin is `src/hypr/plugins/mars-<name>/` with a Makefile whose
  `install` puts `mars-<name>.so` in `~/.local/share/mars/plugins`: `mars-hypr-plugins`
  finds and builds it, for setup.sh and again after every Hyprland update. Its code lives in
  `namespace mars_<name>` (plugins share one process with default visibility), split into
  `common.hpp`, one `.hpp`/`.cpp` pair per part and a `main.cpp` with the hooks and
  `PLUGIN_*`; shared globals are `inline` in their header, and of a named type (an unnamed
  struct gives each `.cpp` its own copy). Code several plugins share lives header-only in
  `src/hypr/plugins/shared/`, in `namespace mars_hypr` under hidden visibility, so each plugin
  keeps its own copy and unloading one never leaves another calling into it.
- **New stow package** → add `stow -R <pkg>` to `setup.sh`. `-R` prunes links to files
  deleted upstream.
- **New user service** → `systemctl --user enable --now` it in `setup.sh`. Deleted
  services are cleaned up automatically.
- **Reloads and restarts** in `setup.sh` go behind `changed NAME PATH...` (true only when
  those files changed since the last run), so a run with nothing new doesn't blink the
  screens or close panels. Slow builds go through `build` (parallel, waited on before the
  reload) or run detached if nothing needs them right away.
- **New autostart daemon** → a user unit in `mars/.config/systemd/user/` (copy
  `mars-nightlight.service`: `PartOf`/`After`/`WantedBy=graphical-session.target`,
  `Slice=app-mars\x2d<feature>.slice`, `Restart=on-failure`), enabled in `setup.sh`
  (`feature_off FEATURE ||` for a switchable one) and listed under its feature's `units` in
  `features.toml`, so Settings > Activity can switch it. Not `hl.exec_cmd`: that is only for
  what needs Hyprland's own process or runs once per login (`autostart.lua`).
- **Per-machine files stay untracked**: `hypr/.config/hypr/monitors.lua`.
  Anything else that must differ per machine works the same way: gitignore it, and
  have `setup.sh` create a default.
- **Generated files** (mars-theme output, caches) → gitignored, never committed.
- **Plans, progress logs, scratch notes** → `NAME.plan.md` (`.gitignore` skips `*.plan.md`),
  never a plain `.md`. When the work ships, move what is still true of the code into its
  README/CONTEXT.md and delete the plan. Committed docs never point at a `.plan.md`: a
  fresh clone doesn't have it.

Hyprland (0.57+) is configured in Lua: `hypr/.config/hypr/hyprland.lua` and the files it
`source()`s. Scripts talk to it in Lua too: `hyprctl dispatch 'hl.dsp...'` and `hyprctl eval`
(the old `dispatch <name> <args>` and `keyword` are gone). hypridle still uses a hyprlang
`.conf` file.

Other machines get a change only once it is committed and pushed.

## Glossary

Each project under `src/` keeps its words in its own `GLOSSARY.md`, listed in the root
`GLOSSARY-MAP.md`; hard-to-reverse decisions go in `docs/adr/` (or `src/<project>/docs/adr/`).
Read the ones for the area before working in it, use their terms, and add a term the moment a
session settles it. Rules: the `domain-modeling` skill in `.agents/skills/`
(`./dev-skill-setup.sh` links the repo's skills for your agent).
