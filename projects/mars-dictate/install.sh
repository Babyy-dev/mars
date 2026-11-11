#!/bin/bash
# mars-dictate's install; setup.sh runs it detached, as it can take a while the first time.
# The venv, the models (~5 GB), and one compile of both for the GPU, so the first dictation
# doesn't wait ~40 s. Each part is skipped when already done, so a rerun takes a second.
# Failures come as a notification; everything is logged to ~/.cache/mars-dictate/install.log.
set -uo pipefail
here=$(cd "$(dirname "$(readlink -f "$0")")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}/mars-dictate
cache=${XDG_CACHE_HOME:-$HOME/.cache}/mars-dictate
venv=$data/venv
mkdir -p "$data/models" "$cache"
exec 9>"$cache/install.lock"
flock -n 9 || exit 0 # one at a time; the one running finishes the job
exec >"$cache/install.log" 2>&1

fail() {
  echo "$1"
  notify-send -u critical "Dictation: $1" "See ~/.cache/mars-dictate/install.log"
  exit 1
}

# The venv: rebuilt when the pins change, or the system Python (a new Python breaks a venv)
want="$(sha1sum <"$here/requirements.txt") $(python3 --version)"
rebuilt=0
if [ "$(cat "$data/venv.stamp" 2>/dev/null)" != "$want" ]; then
  echo "building the venv"
  rm -rf "$venv"
  python3 -m venv "$venv" &&
    "$venv/bin/pip" install -q --disable-pip-version-check -r "$here/requirements.txt" ||
    fail "couldn't install its Python packages"
  echo "$want" >"$data/venv.stamp"
  rebuilt=1
fi

# OpenVINO reports usage to Google Analytics on every import (and can wait seconds on the
# network doing it) unless opted out, which it records in ~/intel
[ "$(cat "$HOME/intel/openvino_telemetry" 2>/dev/null)" = 0 ] ||
  "$venv/bin/python" -c 'import sys; from openvino_telemetry.opt_in_out import main; sys.argv[1:] = ["--opt_out"]; main()' >/dev/null

# The models. The first download needs room for the fp32 speech encoder as well (dropped
# once converted).
first=0
[ -e "$data/ready" ] || first=1
if [ $first = 1 ] && [ "$(df --output=avail -BM "$data" | tail -1 | tr -dc 0-9)" -lt 9000 ]; then
  fail "needs about 9 GB free to download its models"
fi
# Asks the model host only when something's missing or fetch.py's pins changed, so a
# setup.sh run (which runs this every time) doesn't need the network
models_want=$(sha1sum <"$here/fetch.py")
if [ $first = 1 ] || [ "$(cat "$data/models.stamp" 2>/dev/null)" != "$models_want" ]; then
  python3 "$here/fetch.py" "$data/models" || fail "couldn't download its models"
  echo "$models_want" >"$data/models.stamp"
fi

parakeet=$data/models/parakeet-tdt-0.6b-v3
if [ ! -e "$parakeet/encoder-fp16.xml" ]; then
  echo "converting the speech encoder to fp16"
  "$venv/bin/python" - "$parakeet" <<'EOF' || fail "couldn't convert the speech model"
import sys, openvino as ov
d = sys.argv[1]
ov.save_model(ov.convert_model(f"{d}/encoder-model.onnx"), f"{d}/encoder-new.xml", compress_to_fp16=True)
EOF
  mv "$parakeet/encoder-new.bin" "$parakeet/encoder-fp16.bin"
  mv "$parakeet/encoder-new.xml" "$parakeet/encoder-fp16.xml"
fi
rm -f "$parakeet/encoder-model.onnx" "$parakeet/encoder-model.onnx.data"

# Compile both for the GPU once (cached in ~/.cache/mars-dictate), on first install and
# when the venv (OpenVINO) changed
if [ $first = 1 ] || [ $rebuilt = 1 ]; then
  echo "compiling for the GPU"
  PYTHONPATH=$here "$venv/bin/python" -m mars_dictate prepare || fail "couldn't load its models on the GPU"
fi

touch "$data/ready"
# the service waits for "ready"; one already running on an old venv's libraries restarts
if [ $rebuilt = 1 ]; then
  systemctl --user restart mars-dictate.service
else
  systemctl --user start mars-dictate.service
fi
[ $first = 1 ] && notify-send "Dictation is ready" "Hold the Copilot key and talk; let go and it's typed."
echo "done"
