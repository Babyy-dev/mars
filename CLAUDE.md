# Dotfiles (GNU stow)

Two laptops run this repo: this one (marsian) and Judy's (`judy@192.168.1.101`; same
Samsung 940XHA, same Arch). Hers gets every change by **`git pull` + SUPER+SHIFT+R**
(`setup.sh`) and nothing else, so each change must work through that path alone:

- **New package dependency** → add it to `packages.txt`. `root/apply.sh` installs it with
  one password prompt. Never rely on something only installed by hand here. AUR packages
  go on an `aur: <pkg>` line: `setup.sh` builds them with makepkg, and `root/apply.sh`
  installs the result in that same prompt.
- **New root-owned file** → put it under `root/etc/...` and handle it in `root/apply.sh`
  (both its `check` and `apply` modes).
- **No hardcoded `/home/u`** or `marsian` paths. Use `~` or `$HOME` in shell, and
  `os.getenv("HOME")` in Hyprland's Lua.
- **New command people type** (a script in `mars/.local/share/mars/bin`, an alias in
  `aliases.zsh`) → give it a `learn: GROUP: SUMMARY` line and its usage lines, so Settings >
  Commands lists it (format: `src/mars-shell/core/daemon/src/modules/CONTEXT.md`, "settings").
- **Built things** (Hyprland plugins, C helpers) → build them from `setup.sh`, and
  gitignore the outputs.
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
(the old `dispatch <name> <args>` and `keyword` are gone). hyprlock and hypridle
still use hyprlang `.conf` files.

Changes reach her only once they're committed and pushed. Uncommitted work stays here.
