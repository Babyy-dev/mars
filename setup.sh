#!/usr/bin/env bash
# Run as yourself, not with sudo: everything here is per-user (~, systemctl --user,
# the Hyprland session). The system half (root/apply.sh) asks for a password itself.
if [ "$EUID" -eq 0 ]; then
  echo "setup.sh: run it as your user, without sudo (it asks for sudo itself when needed)" >&2
  exit 1
fi
cd "$(dirname "$(readlink -f "$0")")" || exit 1

# Keeping a second machine current is `git pull` + SUPER+SHIFT+R (this script), so
# everything a change needs has to happen here: packages, system files, builds,
# links, services, daemons. Per-machine files stay untracked (monitors.conf).

# AUR packages (packages.txt "aur:" lines) that aren't installed: pacman can't fetch
# them, so build them here as you (makepkg won't run as root). root/apply.sh installs
# the result below, in the same password prompt. -d skips makepkg's dependency check:
# pacman -U installs the dependencies from the repos.
aur_cache=${XDG_CACHE_HOME:-$HOME/.cache}/mars/aur
aur_built=()
for pkg in $(sed -n 's/^aur:[[:space:]]*//p' packages.txt); do
  pacman -T "$pkg" >/dev/null && continue
  mkdir -p "$aur_cache"
  if [ -d "$aur_cache/$pkg/.git" ]; then
    git -C "$aur_cache/$pkg" pull -q --ff-only
  else
    git clone -q "https://aur.archlinux.org/$pkg.git" "$aur_cache/$pkg"
  fi && (cd "$aur_cache/$pkg" && makepkg -df --noconfirm) >"$aur_cache/$pkg.log" 2>&1 ||
    { notify-send -u critical "setup.sh: $pkg (AUR) failed to build" "see $aur_cache/$pkg.log"; continue; }
  while read -r f; do
    [ -f "$f" ] && aur_built+=("$f")
  done < <(cd "$aur_cache/$pkg" && makepkg --packagelist)
done

# System half first (root/apply.sh): missing packages.txt packages, root/etc files.
# Asks for a password only when something is pending: a polkit dialog when run from
# the keybind, sudo in a terminal.
if ! pending=$(root/apply.sh check "${aur_built[@]}"); then
  notify-send "setup.sh needs your password" "$pending"
  hypr_before=$(pacman -Q hyprland 2>/dev/null)
  if [ -t 0 ]; then
    sudo root/apply.sh apply "${aur_built[@]}"
  else
    pkexec "$PWD/root/apply.sh" apply "${aur_built[@]}" >"${XDG_CACHE_HOME:-$HOME/.cache}/mars-setup-root.log" 2>&1
  fi
  case $? in
    0) ;;
    126|127) notify-send "setup.sh: skipped system changes" "$pending" ;;
    *) notify-send -u critical "setup.sh: system changes failed" \
         "see ${XDG_CACHE_HOME:-~/.cache}/mars-setup-root.log" ;;
  esac
  [ "$(pacman -Q hyprland 2>/dev/null)" != "$hypr_before" ] &&
    notify-send -u critical "Hyprland was updated" "Log out and back in: the plugins are built for the new version."
fi

# Render theme/palette.toml first: the configs stowed below import its output.
if ! err=$(./mars/.local/share/mars/bin/mars-theme render 2>&1 >/dev/null); then
  echo "$err" >&2
  notify-send -u critical "setup.sh aborted" "$err"
  exit 1
fi

stow -R zsh
mars-reset-zsh

stow -R anyrun

# systemd ignores a drop-in dir that is itself a symlink, so make it real and let
# stow link just the .conf inside (see ghostty/.config/systemd/user/*.service.d).
d=~/.config/systemd/user/app-com.mitchellh.ghostty.service.d
[ -L "$d" ] && rm "$d"
mkdir -p "$d"
stow -R ghostty
systemctl --user daemon-reload
killall -SIGUSR2 ghostty

stow -R btop
pkill -SIGUSR2 btop

# mars-press Hyprland plugin (experimental); must exist before the reload below
make -s -C projects/mars-press install || notify-send -u critical "mars-press failed to build"
# mars-caret: input method + Hyprland plugin that tell mars-emoji where the text caret is
make -s -C projects/mars-caret install || notify-send -u critical "mars-caret failed to build"
# hyprlock with a canvas widget, for the lock screen's animated Now Bar; mars-lockcanvas.path
# rebuilds it whenever pacman updates hyprlock (it falls back to the stock one meanwhile)
projects/mars-lockcanvas/build.sh || true

# monitors.conf is per machine (nwg-displays writes it; untracked). Start new
# machines on a plain default.
[ -e hypr/.config/hypr/monitors.conf ] ||
  printf '%s\n' '# Per machine, not in git. nwg-displays overwrites this.' 'monitor = , preferred, auto, auto' \
    >hypr/.config/hypr/monitors.conf
stow -R hypr
mars-restart-app hypridle
hyprctl reload
# exec-once only runs at login, so start mars daemons that autostart.conf gained
# since then. "--daemon" launchers are single-instance; others are checked first.
grep -oP '^exec-once\s*=\s*uwsm-app -- \Kmars-.*' hypr/.config/hypr/autostart.conf | while read -r cmd; do
  name=${cmd%% *}
  case $cmd in
    *--daemon*) ;;
    *) pgrep -f "(^|/)$name( |\$)" >/dev/null && continue ;;
  esac
  hyprctl dispatch exec "uwsm-app -- $cmd" >/dev/null
done
pkill -x swaybg
setsid uwsm-app -- swaybg -i ~/.config/mars/theme/wallpaper -m fill >/dev/null 2>&1 &

stow -R swaync
mars-restart-app swaync
mars-restart-app swaync-client

stow -R mars
# A service deleted upstream leaves its enable link (absolute, into this repo) dangling:
# stop it and drop the link.
find ~/.config/systemd/user -xtype l -lname "$PWD/*" | while read -r l; do
  systemctl --user stop "${l##*/}" 2>/dev/null
  rm "$l"
done
systemctl --user daemon-reload
systemctl --user enable --now mars-kbd-backlight-hotkey.service
systemctl --user enable --now mars-power-daemon.service
systemctl --user enable --now mars-fn-keys.service
systemctl --user enable --now mars-lockcanvas.path
# enable --now leaves a running service on its old code: restart the ones whose scripts
# change (they show pop-ups through mars-osd)
systemctl --user try-restart mars-kbd-backlight-hotkey.service mars-power-daemon.service

# localsearch (Nautilus's indexer) defaults to all of $HOME, which pulls in ~/dev's
# source trees: a 1.7 GB index and 1+ GB of RAM. Index only the personal folders;
# Nautilus still searches everywhere else, just without the index.
want="['&DESKTOP', '&DOCUMENTS', '&DOWNLOAD', '&MUSIC', '&PICTURES', '&VIDEOS']"
if [ "$(gsettings get org.freedesktop.Tracker3.Miner.Files index-recursive-directories)" != "$want" ]; then
  gsettings set org.freedesktop.Tracker3.Miner.Files index-recursive-directories "$want"
  localsearch reset --filesystem
fi

# swayosd was replaced by mars-osd (autostart.conf starts it above): stop it, and drop
# the links its stow package left behind
pkill -x swayosd-server
find ~/.config/swayosd -xtype l -delete 2>/dev/null
rmdir ~/.config/swayosd 2>/dev/null

stow -R uwsm
./uwsm/.config/uwsm/env

stow -R waybar
mars-restart-app waybar

# mars-overview's live window capture (C). Optional: without it the overview uses grim.
make -s -C projects/mars-overview/capture ||
  echo "setup.sh: mars-overview-capture didn't build; the overview falls back to grim" >&2

stow -R vscode
stow -R electron

# stow icons
