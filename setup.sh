#!/usr/bin/env bash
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

stow ghostty
killall -SIGUSR2 ghostty

stow btop
pkill -SIGUSR2 btop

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
systemctl --user enable mars-battery-monitor.service
systemctl --user enable --now mars-kbd-backlight-hotkey.service
systemctl --user enable --now mars-overview.service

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

# stow icons
