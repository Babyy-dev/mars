import json
import sys

feels = json.load(open(sys.argv[1]))
print("#pragma once")
for name in ("ENTER", "LEAVE", "FADE"):
    s = feels["springs"][name]
    print(f"inline constexpr SFeel FEEL_{name} = {{{s['response']}, {s['damping']}}};")
print(f"inline constexpr double LEAVE_LIMIT_MS = {feels['numbers']['LEAVE_LIMIT_MS']};")
