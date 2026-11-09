#!/usr/bin/env bash
# Run as yourself, not with sudo: everything here is per-user (~, systemctl --user,
# the Hyprland session). The few system files below ask for sudo on their own.
if [ "$EUID" -eq 0 ]; then
  echo "setup.sh: run it as your user, without sudo (it asks for sudo itself when needed)" >&2
  exit 1
fi
cd "$(dirname "$(readlink -f "$0")")" || exit 1

# Render theme/palette.toml first: the configs stowed below import its output.
if ! err=$(./mars/.local/share/mars/bin/mars-theme render 2>&1 >/dev/null); then
  echo "$err" >&2
  notify-send -u critical "setup.sh aborted" "$err"
  exit 1
fi

stow zsh
mars-reset-zsh

stow anyrun

# systemd ignores a drop-in dir that is itself a symlink, so make it real and let
# stow link just the .conf inside (see ghostty/.config/systemd/user/*.service.d).
d=~/.config/systemd/user/app-com.mitchellh.ghostty.service.d
[ -L "$d" ] && rm "$d"
mkdir -p "$d"
stow ghostty
systemctl --user daemon-reload
killall -SIGUSR2 ghostty

stow btop
pkill -SIGUSR2 btop

# mars-press Hyprland plugin (experimental); must exist before the reload below
make -s -C projects/mars-press install || notify-send -u critical "mars-press failed to build"
# mars-caret: input method + Hyprland plugin that tell mars-emoji where the text caret is
make -s -C projects/mars-caret install || notify-send -u critical "mars-caret failed to build"

stow hypr
mars-restart-app hypridle
hyprctl reload
pkill -x swaybg
setsid uwsm-app -- swaybg -i ~/.config/mars/theme/wallpaper -m fill >/dev/null 2>&1 &

stow swaync
mars-restart-app swaync
mars-restart-app swaync-client

stow mars
systemctl --user daemon-reload
systemctl --user enable --now mars-kbd-backlight-hotkey.service
systemctl --user enable --now mars-power-daemon.service
systemctl --user enable --now mars-fn-keys.service

# localsearch (Nautilus's indexer) defaults to all of $HOME, which pulls in ~/dev's
# source trees: a 1.7 GB index and 1+ GB of RAM. Index only the personal folders;
# Nautilus still searches everywhere else, just without the index.
want="['&DESKTOP', '&DOCUMENTS', '&DOWNLOAD', '&MUSIC', '&PICTURES', '&VIDEOS']"
if [ "$(gsettings get org.freedesktop.Tracker3.Miner.Files index-recursive-directories)" != "$want" ]; then
  gsettings set org.freedesktop.Tracker3.Miner.Files index-recursive-directories "$want"
  localsearch reset --filesystem
fi

# System files that can't be stowed into $HOME (udev wants them root-owned).
# Only asks for sudo when one is missing or out of date.
for src in root/etc/udev/rules.d/*.rules; do
  dst="/${src#root/}"
  cmp -s "$src" "$dst" && continue
  sudo install -Dm644 "$src" "$dst" &&
    sudo udevadm control --reload &&
    sudo udevadm trigger --action=add --subsystem-match=cpu --subsystem-match=power_supply --subsystem-match=platform-profile --subsystem-match=powercap &&
    sudo udevadm trigger --action=bind --subsystem-match=platform --property-match=DRIVER=samsung-galaxybook
done

# hwdb: Fn+F5 as F21, so it gets through keyd (root/etc/udev/hwdb.d).
for src in root/etc/udev/hwdb.d/*.hwdb; do
  dst="/${src#root/}"
  cmp -s "$src" "$dst" && continue
  sudo install -Dm644 "$src" "$dst" &&
    sudo systemd-hwdb update &&
    sudo udevadm trigger --action=change --subsystem-match=input --property-match=ID_INPUT_KEYBOARD=1
done

# keyd turns the Copilot key back into Right Ctrl (root/etc/keyd). Install it
# once with `sudo pacman -S keyd`; until then this is skipped.
if command -v keyd >/dev/null; then
  systemctl is-enabled -q keyd || sudo systemctl enable --now keyd
  for src in root/etc/keyd/*.conf; do
    dst="/${src#root/}"
    cmp -s "$src" "$dst" && continue
    sudo install -Dm644 "$src" "$dst" && sudo keyd reload
  done
fi

stow swayosd
mars-restart-app swayosd-server

stow uwsm
./uwsm/.config/uwsm/env

stow waybar
mars-restart-app waybar

# mars-overview's live window capture (C). Optional: without it the overview uses grim.
make -s -C projects/mars-overview/capture ||
  echo "setup.sh: mars-overview-capture didn't build; the overview falls back to grim" >&2

stow vscode
stow electron

# stow icons
