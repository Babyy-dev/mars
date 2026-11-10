#!/usr/bin/env bash
# How fast the panels open and what the resident UI processes cost: run before and after
# each mars-shell phase (PLAN.md).
#   bench.sh            open each panel 3 times (launch -> its layer is mapped), then memory
#   bench.sh memory     memory only
# Panels flash open and shut on screen while it runs.
set -u
RUNS=3

# namespace | command that toggles it
PANELS=(
  "mars-session|mars-shell toggle session"
  "mars-power|mars-shell toggle power"
  "mars-clipboard|mars-shell toggle clipboard"
  "mars-media|mars-media"
  "mars-emoji|mars-emoji"
)

open_ms() {  # namespace, command...: ms from launch until Hyprland maps the layer
  local ns=$1 t0 t1 n=0
  shift
  t0=$(date +%s%N)
  ("$@" >/dev/null 2>&1 &)
  until hyprctl layers -j | grep -q "\"namespace\": \"$ns\""; do
    ((++n > 500)) && { echo "never"; return; }
  done
  t1=$(date +%s%N)
  echo $(((t1 - t0) / 1000000))
  sleep 0.5
  ("$@" >/dev/null 2>&1 &)  # toggle it shut
  until ! hyprctl layers -j | grep -q "\"namespace\": \"$ns\""; do sleep 0.05; done
  sleep 0.6
}

if [ "${1:-}" != memory ]; then
  echo "open latency (ms, launch -> mapped), $RUNS runs:"
  for entry in "${PANELS[@]}"; do
    ns=${entry%%|*} cmd=${entry#*|}
    command -v "${cmd%% *}" >/dev/null || continue
    times=()
    for _ in $(seq $RUNS); do times+=("$(open_ms "$ns" $cmd)"); done
    printf "  %-16s %s\n" "$ns" "${times[*]}"
  done
fi

echo "resident UI processes (PSS MB; the honest share of memory):"
total=0
for pid in $(pgrep -u "$USER" -f '^(/usr/bin/)?(python3 .*mars-(shell|osd|clipboard-daemon|emoji-daemon|power|media|vpn)|python3 -S -m mars_overview|python3 -m mars_shell|/usr/bin/swaync|/usr/bin/waybar|/usr/lib/polkit-kde|blueberry-tray|[^ ]*/anyrun daemon$)'); do
  name=$(tr '\0' ' ' <"/proc/$pid/cmdline" 2>/dev/null | sed -E 's|^[^ ]*python3 (-S )?(-m )?||; s|[^ ]*/||' | cut -c1-38)
  [ -n "$name" ] || continue
  if pss=$(awk '/^Pss:/ {print $2}' "/proc/$pid/smaps_rollup" 2>/dev/null) && [ -n "$pss" ]; then
    mark=""
  else  # not dumpable (polkit agents): its RSS, an overestimate
    pss=$(awk '/^VmRSS:/ {print $2}' "/proc/$pid/status") mark=" (RSS)"
  fi
  printf "  %-40s %6.1f%s\n" "$name" "$(echo "$pss / 1024" | bc -l)" "$mark"
  total=$((total + pss))
done
printf "  %-40s %6.1f\n" "total" "$(echo "$total / 1024" | bc -l)"
