#!/usr/bin/env bash
cd "$(dirname "$(readlink -f "$0")")" || exit 1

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
setsid uwsm-app -- swaybg -i ~/Downloads/55.png -m fill >/dev/null 2>&1 &

stow swaync
mars-restart-app swaync
mars-restart-app swaync-client

stow mars
systemctl --user daemon-reload
systemctl --user enable mars-battery-monitor.service
systemctl --user enable --now mars-kbd-backlight-hotkey.service

stow swayosd
mars-restart-app swayosd-server

stow uwsm
./uwsm/.config/uwsm/env

stow waybar
mars-restart-app waybar

stow vscode

# stow icons
