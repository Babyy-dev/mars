#!/bin/bash
set -euo pipefail
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
target=${CARGO_TARGET_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/mars/core-target}
bin=$target/release
work=$target/bench
mkdir -p "$work"
flag=$XDG_RUNTIME_DIR/mars-next-measuring
until [ ! -e "$flag" ]; do sleep 30; done

pids=()
cleanup() {
  for p in "${pids[@]}"; do kill "$p" 2>/dev/null || true; done
  [ -f "$XDG_RUNTIME_DIR/mars-dev/core.pid" ] && kill "$(cat "$XDG_RUNTIME_DIR/mars-dev/core.pid")" 2>/dev/null || true
  rm -rf "$work/m1"
}
trap cleanup EXIT

g++ -O2 -std=c++17 -fPIC "$here/qt/m1_decode.cpp" -o "$work/m1_decode" $(pkg-config --cflags --libs Qt6Core)
"$bin/m1" "$work/m1"
"$work/m1_decode" "$work"/m1/*.json

"$bin/mars-core" --profile dev 2>"$work/dev-core.log" &
sleep 0.5
sock=$XDG_RUNTIME_DIR/mars-dev/core.sock

"$bin/m6" "$sock"

"$bin/m2" zbus-server >"$work/zbus-name" &
pids+=($!)
sleep 0.5
name=$(head -1 "$work/zbus-name")
M2_LABEL=" (idle)" "$bin/m2" core "$sock"
M2_LABEL=" (idle)" "$bin/m2" zbus "$name"

for _ in $(seq "$(nproc)"); do
  sh -c 'while :; do :; done' &
  pids+=($!)
done
sleep 1
M2_LABEL=" (under load)" "$bin/m2" core "$sock"
M2_LABEL=" (under load)" "$bin/m2" zbus "$name"
