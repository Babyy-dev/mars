import json, os, subprocess, sys

here = os.path.dirname(os.path.abspath(__file__))
fixture = os.path.join(here, "../../core/daemon/tests/fixtures/arrangement/snap.json")
cases = json.load(open(sys.argv[2] if len(sys.argv) > 2 else fixture))


def line(case):
    moving, at, others = case["moving"], case["at"], case["others"]
    words = [moving["w"], moving["h"], at["x"], at["y"], len(others)]
    for other in others:
        words += [other["x"], other["y"], other["w"], other["h"]]
    return " ".join(str(word) for word in words)


given = "\n".join(line(case) for case in cases) + "\n"
landed = subprocess.run([sys.argv[1]], input=given, capture_output=True, text=True).stdout.split("\n")[:-1]
wrong = 0
for number, (case, got) in enumerate(zip(cases, landed)):
    want = f"{case['lands']['x']:.0f} {case['lands']['y']:.0f}"
    if got != want:
        wrong += 1
        print(f"DIFF case {number}: lands {got}, fixture {want}")
if len(landed) != len(cases):
    wrong += 1
    print(f"DIFF: {len(cases)} cases, {len(landed)} answers")
print(f"{len(cases)} cases, {wrong} differ")
sys.exit(1 if wrong else 0)
