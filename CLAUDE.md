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
- **No hardcoded `/home/u`** or `marsian` paths. Use `~`, `$HOME`, or `$HOME/...`
  in Hyprland (hyprlang expands env vars). anyrun CSS can't, so it's rendered by mars-theme.
- **Built things** (Hyprland plugins, C helpers) → build them from `setup.sh`, and
  gitignore the outputs.
- **New stow package** → add `stow -R <pkg>` to `setup.sh`. `-R` prunes links to files
  deleted upstream.
- **New user service** → `systemctl --user enable --now` it in `setup.sh`. Deleted
  services are cleaned up automatically.
- **New autostart daemon** → `exec-once = uwsm-app -- mars-...` in autostart.conf.
  `setup.sh` starts ones added since login. Make `--daemon` launchers single-instance.
- **Per-machine files stay untracked**: `hypr/.config/hypr/monitors.conf` (and `.lua`).
  Anything else that must differ per machine works the same way: gitignore it, and
  have `setup.sh` create a default.
- **Generated files** (mars-theme output, caches) → gitignored, never committed.

Changes reach her only once they're committed and pushed. Uncommitted work stays here.
