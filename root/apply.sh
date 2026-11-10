#!/usr/bin/env bash
# The system-wide half of setup.sh: packages.txt and the root-owned files under root/etc.
#   root/apply.sh check [pkg-file...]   as the user: prints what's pending, exits 1 if anything is
#   root/apply.sh apply [pkg-file...]   as root (setup.sh runs it through pkexec, or sudo in a terminal)
# pkg-files are AUR packages setup.sh just built (packages.txt "aur:" lines), to install.
# Everything is idempotent, so setup.sh only asks for a password when check finds work.
cd "$(dirname "$(readlink -f "$0")")/.." || exit 1
mode=${1:-check}
shift
aur_built=("$@")

packages=$(grep -v -e '^[[:space:]]*#' -e '^aur:' packages.txt)
# shellcheck disable=SC2086  # word-splitting the package list is the point
missing=$(pacman -T $packages | tr '\n' ' ')
changed() { ! cmp -s "$1" "/${1#root/}"; }
# /etc/sudoers.d and /etc/polkit-1/rules.d are root-only, so check (as the user) can't read
# them: apply keeps a readable copy of each file it installed there under /var/lib/mars, and
# that's what gets compared.
record() { echo "/var/lib/mars/${1#root/etc/}"; }
changed_hidden() { ! cmp -s "$1" "$(record "$1")"; }
# With systemd-resolved, /etc/resolv.conf should be its stub (127.0.0.53): then a VPN's DNS
# (wg-quick -> resolvconf -> resolved) takes every lookup. Pointing it at resolved's upstream
# list instead hands programs the Wi-Fi's DNS servers directly, past the tunnel.
stub_resolv() {
  ! systemctl is-enabled -q systemd-resolved 2>/dev/null ||
    [ "$(readlink /etc/resolv.conf)" = /run/systemd/resolve/stub-resolv.conf ]
}
shopt -s nullglob

if [ "$mode" = check ]; then
  pending=()
  [ -n "${missing// }" ] && pending+=("install: $missing")
  [ ${#aur_built[@]} -gt 0 ] && pending+=("install (AUR): ${aur_built[*]##*/}")
  for f in root/etc/udev/rules.d/*.rules root/etc/udev/hwdb.d/*.hwdb root/etc/keyd/*.conf \
    root/etc/pacman.d/hooks/*.hook root/etc/mars/* root/etc/systemd/system/* \
    root/etc/systemd/networkd.conf.d/*.conf; do
    changed "$f" && pending+=("${f#root}")
  done
  for f in root/etc/polkit-1/rules.d/*.rules root/etc/sudoers.d/*; do
    changed_hidden "$f" && pending+=("${f#root}")
  done
  systemctl is-enabled -q keyd 2>/dev/null || pending+=("enable keyd")
  stub_resolv || pending+=("/etc/resolv.conf -> systemd-resolved's stub (VPN DNS)")
  [ -e /var/lib/mars-vpn/profiles.json ] || pending+=("mars-vpn profile list")
  mapfile -t -O ${#pending[@]} pending < <(root/etc/mars/vscode-patch check)
  [ ${#pending[@]} -eq 0 ] && exit 0
  printf '%s\n' "${pending[@]}"
  exit 1
fi

[ "$EUID" -eq 0 ] || { echo "apply runs as root (setup.sh does this)" >&2; exit 1; }
set -e

# pacman hooks and the scripts they run (root/etc/pacman.d/hooks, root/etc/mars), in place
# before the installs below so their hooks fire
for src in root/etc/mars/*; do
  changed "$src" && install -Dm755 "$src" "/${src#root/}"
done
for src in root/etc/pacman.d/hooks/*.hook; do
  changed "$src" && install -Dm644 "$src" "/${src#root/}"
done

# Packages can fail for reasons outside this repo (a mirror mid-sync 404s): note it, apply
# everything else anyway, and exit 1 at the end so setup.sh reports it.
pkg_failed=0
# -Sy then -Su, not -S: installing against a stale package db 404s, and -Sy alone is a
# partial upgrade, which Arch doesn't support.
if [ -n "${missing// }" ]; then
  # systemd-resolvconf (wg-quick's DNS = through resolved) conflicts with openresolv, and
  # --noconfirm answers pacman's "remove it?" with no: swap it out first
  if [[ " $missing " == *" systemd-resolvconf "* ]] && pacman -Q openresolv >/dev/null 2>&1; then
    pacman -Rdd --noconfirm openresolv || pkg_failed=1
  fi
  # A name the repos don't have (an AUR package listed without "aur:", a rename) would make
  # pacman refuse the whole list: sync first, then install the rest and report it.
  pacman -Sy --noconfirm || pkg_failed=1
  known=() unknown=()
  for p in $missing; do
    if pacman -Si "${p%%[<>=]*}" >/dev/null 2>&1; then known+=("$p"); else unknown+=("$p"); fi
  done
  [ ${#unknown[@]} -gt 0 ] && { echo "not in the repos: ${unknown[*]}" >&2; pkg_failed=1; }
  pacman -Su --needed --noconfirm "${known[@]}" || pkg_failed=1
fi
# AUR packages setup.sh built; -U pulls their dependencies from the repos
if [ ${#aur_built[@]} -gt 0 ]; then
  pacman -U --needed --noconfirm "${aur_built[@]}" || pkg_failed=1
fi

# VS Code's stylesheet loader (mars-vscode.hook reapplies it after every update)
/etc/mars/vscode-patch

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

# sudo drop-ins (root/etc/sudoers.d): each is checked with visudo on its own, then the whole
# config again once it's in place, and taken back out if that fails, so a bad file can't
# leave sudo unusable.
for src in root/etc/sudoers.d/*; do
  changed_hidden "$src" || continue
  dst=/${src#root/}
  if ! visudo -cqf "$src"; then
    echo "skipping $dst: visudo rejects it" >&2
    pkg_failed=1
    continue
  fi
  backup=$(mktemp)
  had=0
  [ -e "$dst" ] && cp -p "$dst" "$backup" && had=1
  install -Dm440 "$src" "$dst"
  if visudo -cq; then
    install -Dm644 "$src" "$(record "$src")"
  else
    echo "rolling back $dst: sudo's config doesn't parse with it" >&2
    if [ $had = 1 ]; then cp -p "$backup" "$dst"; else rm -f "$dst"; fi
    pkg_failed=1
  fi
  rm -f "$backup"
done

# mars-vpn: connect/disconnect without a password (polkit), the kill switch unit, networkd
# leaving wg-quick's routing rules alone, resolved's stub for VPN DNS, and the list of
# profiles in /etc/wireguard (vpn-helper keeps it current)
for src in root/etc/polkit-1/rules.d/*.rules; do
  changed "$src" && install -Dm644 "$src" "/${src#root/}"
  changed_hidden "$src" && install -Dm644 "$src" "$(record "$src")"
done
units=0
for src in root/etc/systemd/system/*; do
  changed "$src" && install -Dm644 "$src" "/${src#root/}" && units=1
done
[ $units = 1 ] && systemctl daemon-reload
# networkd only reads networkd.conf at start; the restart re-asks DHCP (a second's blip)
networkd=0
for src in root/etc/systemd/networkd.conf.d/*.conf; do
  changed "$src" && install -Dm644 "$src" "/${src#root/}" && networkd=1
done
[ $networkd = 1 ] && systemctl try-restart systemd-networkd
stub_resolv || ln -sf /run/systemd/resolve/stub-resolv.conf /etc/resolv.conf
/etc/mars/vpn-helper index
exit $pkg_failed
