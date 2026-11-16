import json, os, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(here, "../../../mars-legacy"))
from mars_shell.shared import spring as S

table = json.load(open(os.path.join(here, "../feels.json")))
springs = {name: (f["response"], f["damping"]) for name, f in table["springs"].items()}
envelopes = {name: (f["attack"], f["release"]) for name, f in table["envelopes"].items()}


def table_differences():
    bad = 0
    py_pairs = {n: v for n, v in vars(S).items() if n.isupper() and isinstance(v, tuple) and len(v) == 2}
    for name, value in sorted(py_pairs.items()):
        ours = springs.get(name, envelopes.get(name))
        if ours != value:
            bad += 1
            print(f"TABLE {name}: spring.py {value}, feels.json {ours}")
    for name in sorted(set(springs) | set(envelopes)):
        if name not in py_pairs:
            bad += 1
            print(f"TABLE {name}: in feels.json only")
    if table["numbers"]["LEAVE_LIMIT_MS"] != S.LEAVE_LIMIT_MS:
        bad += 1
        print("TABLE LEAVE_LIMIT_MS differs")
    print(f"table: {len(springs)} springs + {len(envelopes)} envelopes, {bad} differ from spring.py")
    return bad


bad = table_differences()


def python_curves(hz):
    out = []
    for name, feel in springs.items():
        sp = S.Spring.feel(feel, 0.0)
        sp.target = 1.0
        t, peak, first, at = 0.0, 0.0, True, [0, 0, 0, 0]
        marks = [0.05, 0.1, 0.2, 0.3]
        while True:
            dt = 1 / 60 if first else 1 / hz
            first = False
            moving = sp.step(dt)
            t += dt
            for i, m in enumerate(marks):
                if at[i] == 0 and t >= m - 1e-9:
                    at[i] = sp.value
            peak = max(peak, sp.value)
            if not moving or t > 5:
                break
        out.append(f"{hz:g} {name} {(peak - 1) * 100:.2f} {t * 1000:.0f} " + " ".join(f"{a:.5f}" for a in at))
    return out

args = [w for name, (r, d) in springs.items() for w in (name, repr(r), repr(d))]
py = python_curves(120) + python_curves(60)
cpp = subprocess.run([sys.argv[1], *args], capture_output=True, text=True).stdout.split("\n")[:-1]
curves = 0
for a, b in zip(py, cpp):
    same = a == b
    curves += not same
    print(("same " if same else "DIFF ") + b + ("" if same else f"   python: {a}"))
if len(py) != len(cpp):
    curves += 1
    print(f"DIFF: {len(py)} python curves, {len(cpp)} C++")
print(f"{len(py)} curves, {curves} differ")
sys.exit(1 if bad or curves else 0)
