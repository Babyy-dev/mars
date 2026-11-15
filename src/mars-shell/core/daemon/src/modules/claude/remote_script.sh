d="${CLAUDE_CONFIG_DIR:-$HOME/.claude}"
declare -A path stamp sent
prev=-
while :; do
  out=
  for f in "$d"/sessions/*.json; do
    [[ -f $f ]] || continue
    body=$(< "$f") || continue
    body=${body//$'\n'/ }
    pid=${f##*/}; pid=${pid%.json}
    start=-
    if [[ -r /proc/$pid/stat ]]; then
      s=$(< "/proc/$pid/stat"); s=${s##*) }
      read -ra a <<< "$s"; start=${a[19]:--}
    fi
    out+="S $pid $start $body"$'\n'
    [[ $body =~ \"sessionId\":\"([^\"]+)\" ]] || continue
    id=${BASH_REMATCH[1]}
    t=${path[$id]}
    [[ -f $t ]] || { t=$(ls "$d"/projects/*/"$id".jsonl 2> /dev/null | head -n 1); path[$id]=$t; }
    [[ -n $t ]] || continue
    st=$(stat -c '%s %Y' "$t" 2> /dev/null) || continue
    [[ ${stamp[$id]} == "$st" ]] && continue
    stamp[$id]=$st
    lines=$(tail -c TAIL "$t" | awk -v cut=$(( ${st% *} > TAIL )) '
      NR == 1 && cut { next }
      index($0, "\"type\":\"custom-title\"") { c = $0 }
      index($0, "\"type\":\"ai-title\"") { a = $0 }
      index($0, "\"type\":\"last-prompt\"") { p = $0 }
      index($0, "\"isSidechain\":true") == 0 &&
        ((index($0, "\"type\":\"assistant\"") && index($0, "\"tool_use\"")) ||
         (index($0, "\"type\":\"user\"") && index($0, "\"tool_result\"") == 0)) { s = $0 }
      END { if (c != "") print c; if (a != "") print a; if (p != "") print p; if (s != "") print s }')
    [[ ${sent[$id]} == "$lines" ]] && continue
    sent[$id]=$lines
    printf 'T %s\n' "$id"; [[ -z $lines ]] || printf '%s\n' "$lines"; printf '.\n'
  done
  [[ $out == "$prev" ]] || { printf 'L\n%s.\n' "$out"; prev=$out; }
  if read -t 1 _; then :; elif (( $? <= 128 )); then exit 0; fi
done
