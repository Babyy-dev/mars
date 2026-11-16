#!/usr/bin/env python3
import json, os, socket, sys, time

USAGE = "usage: panelmem.py --front SOCK --pid PID --release-ms MS PANEL...   -> JSON on stdout"

a = sys.argv[1:]
def opt(n):
    i = a.index(n); v = a[i + 1]; del a[i:i + 2]; return v
try:
    FRONT, PID, REL = opt("--front"), opt("--pid"), int(opt("--release-ms")) / 1000
except (ValueError, IndexError):
    sys.exit(USAGE)

def mem():
    out = {}
    for line in open(f"/proc/{PID}/smaps_rollup"):
        k, _, v = line.partition(":")
        out[k] = int(v.split()[0]) / 1024 if v.strip().endswith("kB") else 0
    threads = len(os.listdir(f"/proc/{PID}/task"))
    return {"pss": round(out["Pss"], 1), "private": round(out["Private_Clean"] + out["Private_Dirty"], 1), "threads": threads}

def send(*w):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM); s.sendto("\0".join(w).encode(), FRONT); s.close()

res = {}
time.sleep(1.0); res["bar_only"] = mem()
time.sleep(3.0); res["bar_and_warm"] = mem()
for p in a:
    send("open", p); time.sleep(1.5); o = mem()
    send("close", p); time.sleep(1.0); c = mem()
    time.sleep(REL + 1.5); r = mem()
    res[p] = {"open": o, "closed": c, "released": r}
    print(p, res[p], file=sys.stderr, flush=True)
res["end"] = mem()
print(json.dumps(res, indent=1))
