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
# links, services, daemons. Per-machine files stay untracked (monitors.lua).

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
# mars-shell-send: how keys and clicks reach mars-shell in ~1 ms (without it they still
# work, through Python, ~30 ms slower)
make -s -C projects/mars-shell install || notify-send -u critical "mars-shell-send failed to build"
# A rebuilt mars-caret replaces the file the running one was started from: stop that one,
# and the autostart loop below starts the new one.
for pid in $(pgrep -x mars-caret); do
  case $(readlink "/proc/$pid/exe") in *" (deleted)") kill "$pid" ;; esac
done
# hyprlock with a canvas widget, for the lock screen's animated Now Bar; mars-lockcanvas.path
# rebuilds it whenever pacman updates hyprlock (it falls back to the stock one meanwhile)
projects/mars-lockcanvas/build.sh || true

# monitors.lua is per machine (nwg-displays writes it; untracked). A machine set up before
# Hyprland 0.57 has its monitor= lines in monitors.conf instead: carry them over. Otherwise
# start on a plain default.
if [ ! -e hypr/.config/hypr/monitors.lua ]; then
  python3 - hypr/.config/hypr/monitors.conf >hypr/.config/hypr/monitors.lua <<'EOF'
import sys
print("-- Per machine, not in git. nwg-displays overwrites this.")
rules = []
try:
    for line in open(sys.argv[1]):
        key, _, value = line.split("#")[0].partition("=")
        if key.strip() == "monitor" and value.strip():
            rules.append([f.strip() for f in value.split(",")])
except OSError:
    pass
for f in rules or [["", "preferred", "auto", "auto"]]:
    if len(f) > 1 and f[1] == "disable":
        print(f'hl.monitor({{ output = "{f[0]}", disabled = true }})')
        continue
    fields = dict(zip(["output", "mode", "position", "scale"], f[:4]))
    fields.update(zip(f[4::2], f[5::2]))  # trailing key, value pairs: vrr, mirror, transform, ...
    def lua(v):
        try:
            float(v)
            return v
        except ValueError:
            return f'"{v}"'
    print("hl.monitor({ " + ", ".join(f"{k} = {lua(v)}" for k, v in fields.items()) + " })")
EOF
fi
stow -R hypr
mars-restart-app hypridle
# Right after an update the session still runs the old Hyprland (the notification above
# says to log out): don't hand it a config written for the new one.
running=$(hyprctl version 2>/dev/null | awk 'NR == 1 { print $2 }')
installed=$(pacman -Q hyprland | awk '{ sub(/-[^-]*$/, "", $2); print $2 }')
if [ "$running" = "$installed" ]; then
  hyprctl reload
  # mars-shell holds the panels' code from when it started: stop it (a panel open right
  # now just closes), wait for it to go, and the loop below starts it on the new code.
  if read -r pid 2>/dev/null <"${XDG_RUNTIME_DIR:-/tmp}/mars-shell.pid" && kill "$pid" 2>/dev/null; then
    for _ in $(seq 40); do kill -0 "$pid" 2>/dev/null || break; sleep 0.05; done
  fi
  # autostart.lua only runs at login, so start mars daemons it gained since then.
  # "--daemon" launchers are single-instance; others are checked first.
  grep -oP '^\s*hl\.exec_cmd\("uwsm-app -- \Kmars-[^"]*' hypr/.config/hypr/autostart.lua | while read -r cmd; do
    name=${cmd%% *}
    case $cmd in
      *--daemon*) ;;
      *) pgrep -f "(^|/)$name( |\$)" >/dev/null && continue ;;
    esac
    hyprctl dispatch "hl.dsp.exec_cmd('uwsm-app -- $cmd')" >/dev/null
  done
fi
pkill -x swaybg
setsid uwsm-app -- swaybg -i ~/.config/mars/theme/wallpaper -m fill >/dev/null 2>&1 &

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
systemctl --user enable --now mars-vpn-daemon.service
# enable --now leaves a running service on its old code: restart the ones whose scripts
# change (they show pop-ups through mars-osd)
systemctl --user try-restart mars-kbd-backlight-hotkey.service mars-power-daemon.service \
  mars-vpn-daemon.service

# localsearch (Nautilus's indexer) defaults to all of $HOME, which pulls in ~/dev's
# source trees: a 1.7 GB index and 1+ GB of RAM. Index only the personal folders;
# Nautilus still searches everywhere else, just without the index.
want="['&DESKTOP', '&DOCUMENTS', '&DOWNLOAD', '&MUSIC', '&PICTURES', '&VIDEOS']"
if [ "$(gsettings get org.freedesktop.Tracker3.Miner.Files index-recursive-directories)" != "$want" ]; then
  gsettings set org.freedesktop.Tracker3.Miner.Files index-recursive-directories "$want"
  localsearch reset --filesystem
fi

# blueberry was replaced by the Bluetooth panel (mars-bluetooth, in mars-shell); its tray's
# autostart is off (mars/.config/autostart): stop one an old blueberry window left running
pkill -x blueberry-tray

# iwgtk was replaced by the Wi-Fi panel (mars-wifi, in mars-shell); its tray indicator's
# autostart is off (mars/.config/autostart): stop the one running since login
pkill -x iwgtk

# swaync was replaced by mars-shell's notifications (it owns the bus name once swaync is
# gone): stop it, and drop the links its stow package left behind
pkill -x swaync
find ~/.config/swaync -xtype l -delete 2>/dev/null
rmdir ~/.config/swaync 2>/dev/null

# the emoji picker moved into mars-shell: stop the daemon it used to be
pkill -f 'bin/mars-emoji-daemon( |$)'

# swayosd was replaced by mars-osd (the OSD panel in mars-shell): stop it, and drop
# the links its stow package left behind
pkill -x swayosd-server
find ~/.config/swayosd -xtype l -delete 2>/dev/null
rmdir ~/.config/swayosd 2>/dev/null
# mars-osd was its own daemon until it moved into mars-shell: stop the one from login
pkill -f 'mars-osd --daemon'

stow -R uwsm
./uwsm/.config/uwsm/env

stow -R waybar
mars-restart-app waybar

# mars-overview's live window capture (C). Optional: without it the overview uses grim.
make -s -C projects/mars-overview/capture ||
  echo "setup.sh: mars-overview-capture didn't build; the overview falls back to grim" >&2

stow -R vscode
stow -R electron

# Ferdium: each service's notifications say which service they're from (the script tags
# them; mars-shell shows the name). It's read when a service loads, so a recipe added since
# the last run gets it here; one Ferdium updated in place loses it until the next run.
for recipe in ~/.config/Ferdium/recipes/*/package.json; do
  [ -e "$recipe" ] && ln -sfn ~/.local/share/mars/data/ferdium-user.js "${recipe%/package.json}/user.js"
done

# stow icons
