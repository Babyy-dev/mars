#!/bin/sh
# Build hyprlock with canvas.patch, the same version as the system's /usr/bin/hyprlock,
# into ~/.local/share/mars/plugins/hyprlock/hyprlock (mars-screen-lock runs it, and
# the system's hyprlock if it's missing or won't start). Does nothing when that build
# is already of this version and this patch. Run by setup.sh, and by
# mars-lockcanvas.path whenever pacman updates hyprlock.
set -eu
# one build at a time (setup.sh starts it detached, mars-lockcanvas.path too): a second
# one waits, then finds the stamp current and stops
exec 9>"${XDG_RUNTIME_DIR:-/tmp}/mars-lockcanvas.lock"
flock 9
here=$(cd "$(dirname "$0")" && pwd)
dest=$HOME/.local/share/mars/plugins/hyprlock
work=${XDG_CACHE_HOME:-$HOME/.cache}/mars-lockcanvas
version=$(/usr/bin/hyprlock --version | grep -o 'v[0-9][0-9.]*' | head -1)
stamp="$version $(sha1sum "$here/canvas.patch" | cut -c1-12)"

[ -x "$dest/hyprlock" ] && [ "$(cat "$dest/stamp" 2>/dev/null)" = "$stamp" ] && exit 0

fail() {
    # keep whatever build there is: an older one still locks fine, with the canvas
    notify-send -u critical "hyprlock canvas: $1" "Locking with the previous build (or the stock hyprlock). See projects/mars-lockcanvas/README.md." || true
    echo "mars-lockcanvas: $1" >&2
    exit 1
}

rm -rf "$work"
mkdir -p "$work"
git -c advice.detachedHead=false clone -q --depth 1 --branch "$version" https://github.com/hyprwm/hyprlock "$work/src" || fail "can't fetch hyprlock $version"
git -C "$work/src" apply "$here/canvas.patch" || fail "the patch doesn't apply to hyprlock $version"
cmake -S "$work/src" -B "$work/src/build" -DCMAKE_BUILD_TYPE=Release -G Ninja >"$work/build.log" 2>&1 &&
    cmake --build "$work/src/build" -j"$(nproc)" >>"$work/build.log" 2>&1 || fail "hyprlock $version didn't build ($work/build.log)"
"$work/src/build/hyprlock" --version >/dev/null 2>&1 || fail "the build of hyprlock $version doesn't run"

install -Dm755 "$work/src/build/hyprlock" "$dest/hyprlock.new"
mv "$dest/hyprlock.new" "$dest/hyprlock" # whole, at once: a lock starting meanwhile gets one or the other
echo "$stamp" >"$dest/stamp"
rm -rf "$work"
echo "mars-lockcanvas: built hyprlock $version with the canvas"
