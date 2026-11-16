#!/usr/bin/env python3
import json, re, statistics, sys

USAGE = """usage: typinglat.py UI_LOG [PANEL]     PANEL: whose window carries the marks (launcher)
       typinglat.py --gtk RECS.json    the Python bench's records (t, pres in us)"""

def summary(ms):
    ms = sorted(ms)
    if not ms:
        return {"n": 0}
    p95 = ms[min(len(ms) - 1, int(round(0.95 * (len(ms) - 1))))]
    return {"n": len(ms), "median": round(statistics.median(ms), 1), "p95": round(p95, 1),
            "worst": round(ms[-1], 1), "best": round(ms[0], 1)}

if len(sys.argv) < 2:
    sys.exit(USAGE)

if sys.argv[1] == "--gtk":
    recs = json.load(open(sys.argv[2]))
    ms = [(r["pres"] - r["t"]) / 1000 for r in recs if r.get("pres")]
    print(json.dumps({"keys": len(recs), "shown": summary(ms), "missing": len(recs) - len(ms)}, indent=1))
    sys.exit()

log = open(sys.argv[1], errors="replace").read().splitlines()
panel = sys.argv[2] if len(sys.argv) > 2 else "launcher"
keys = []
first_presented = {}
for line in log:
    m = re.search(r"timing hands key ([0-9.]+) (-?\d+)", line)
    if m:
        keys.append((float(m.group(1)), int(m.group(2))))
        continue
    m = re.search(rf"timing {panel} present ([0-9.]+) (.*)", line)
    if m:
        t = float(m.group(1))
        for tag in m.group(2).split():
            first_presented.setdefault(tag, t)
echo = [(first_presented[f"q{g}"] - t) * 1000 for t, g in keys if f"q{g}" in first_presented]
rows = [(first_presented[f"r{g}"] - t) * 1000 for t, g in keys if f"r{g}" in first_presented]
print(json.dumps({"keys": len(keys), "echo": summary(echo), "rows": summary(rows),
                  "rows_missing": len(keys) - len(rows)}, indent=1))
