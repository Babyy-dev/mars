#!/usr/bin/env bash
# The system-wide half of setup.sh: packages.txt and the root-owned files under root/etc.
#   root/apply.sh check   as the user: prints what's pending, exits 1 if anything is
#   root/apply.sh apply   as root (setup.sh runs it through pkexec, or sudo in a terminal)
# Everything is idempotent, so setup.sh only asks for a password when check finds work.
cd "$(dirname "$(readlink -f "$0")")/.." || exit 1

packages=$(grep -v '^[[:space:]]*#' packages.txt)
# shellcheck disable=SC2086  # word-splitting the package list is the point
missing=$(pacman -T $packages | tr '\n' ' ')
changed() { ! cmp -s "$1" "/${1#root/}"; }
shopt -s nullglob

if [ "${1:-check}" = check ]; then
  pending=()
  [ -n "${missing// }" ] && pending+=("install: $missing")
  for f in root/etc/udev/rules.d/*.rules root/etc/udev/hwdb.d/*.hwdb root/etc/keyd/*.conf; do
    changed "$f" && pending+=("${f#root}")
  done
  systemctl is-enabled -q keyd 2>/dev/null || pending+=("enable keyd")
  [ ${#pending[@]} -eq 0 ] && exit 0
  printf '%s\n' "${pending[@]}"
  exit 1
fi

[ "$EUID" -eq 0 ] || { echo "apply runs as root (setup.sh does this)" >&2; exit 1; }
set -e

# -Syu, not -S: installing against a stale package db 404s, and -Sy alone is a
# partial upgrade, which Arch doesn't support.
if [ -n "${missing// }" ]; then
  # shellcheck disable=SC2086
  pacman -Syu --needed --noconfirm $missing
fi

# udev: power/charge-limit permissions for mars-power (root/etc/udev/rules.d)
rules=0
for src in root/etc/udev/rules.d/*.rules; do
  changed "$src" && install -Dm644 "$src" "/${src#root/}" && rules=1
done
if [ $rules = 1 ]; then
  udevadm control --reload
  udevadm trigger --action=add --subsystem-match=cpu --subsystem-match=power_supply --subsystem-match=platform-profile --subsystem-match=powercap
  udevadm trigger --action=bind --subsystem-match=platform --property-match=DRIVER=samsung-galaxybook
fi

# hwdb: Fn+F5 as F21, so it gets through keyd (root/etc/udev/hwdb.d)
hwdb=0
for src in root/etc/udev/hwdb.d/*.hwdb; do
  changed "$src" && install -Dm644 "$src" "/${src#root/}" && hwdb=1
done
if [ $hwdb = 1 ]; then
  systemd-hwdb update
  udevadm trigger --action=change --subsystem-match=input --property-match=ID_INPUT_KEYBOARD=1
fi

# keyd turns the Copilot key back into Right Ctrl (root/etc/keyd)
keyd=0
for src in root/etc/keyd/*.conf; do
  changed "$src" && install -Dm644 "$src" "/${src#root/}" && keyd=1
done
systemctl is-enabled -q keyd || systemctl enable --now keyd
[ $keyd = 1 ] && keyd reload
exit 0
