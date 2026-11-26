import json, math, os, subprocess, sys
here = os.path.dirname(os.path.abspath(__file__))

table = json.load(open(os.path.join(here, "../feels.json")))
springs = {name: (f["response"], f["damping"]) for name, f in table["springs"].items()}


class Spring:
    def __init__(self, response, damping):
        w = 2 * math.pi / response
        self.k, self.c = w * w, 2 * damping * w
        self.value, self.target, self.speed = 0.0, 1.0, 0.0

    def step(self, dt):
        n = max(1, int(dt / 0.004))
        h = dt / n
        for _ in range(n):
            self.speed += (self.k * (self.target - self.value) - self.c * self.speed) * h
            self.value += self.speed * h
        if abs(self.target - self.value) < 1e-3 and abs(self.speed) < 1e-2:
            self.value, self.speed = self.target, 0.0
            return False
        return True


def reference_curves(hz):
    out = []
    for name, feel in springs.items():
        sp = Spring(*feel)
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
ref = reference_curves(120) + reference_curves(60)
cpp = subprocess.run([sys.argv[1], *args], capture_output=True, text=True).stdout.split("\n")[:-1]
curves = 0
for a, b in zip(ref, cpp):
    same = a == b
    curves += not same
    print(("same " if same else "DIFF ") + b + ("" if same else f"   reference: {a}"))
if len(ref) != len(cpp):
    curves += 1
    print(f"DIFF: {len(ref)} reference curves, {len(cpp)} C++")
print(f"{len(ref)} curves, {curves} differ")
sys.exit(1 if curves else 0)
