import json, math, sys
sys.path.insert(0, sys.argv[1] + "/src/mars-legacy")
from mars_shell.shared import spring as S

STEP_S = 0.001
MAX_SAMPLES = 5000


def css_linear(path, samples):
    path = path + [1.0]
    last = len(path) - 1
    points = [path[round(i * last / samples)] for i in range(samples + 1)]
    return "linear(" + ", ".join(f"{v:.3f}".rstrip("0").rstrip(".") or "0" for v in points) + ")", last


def mars_theme_spring_easing(feel, samples=40):
    spring = S.Spring.feel(feel)
    spring.target, path = 1.0, [0.0]
    while spring.step(STEP_S) and len(path) < MAX_SAMPLES:
        path.append(spring.value)
    return css_linear(path, samples)


def easing_from_feels_json(response, damping, samples=40):
    w = 2 * math.pi / response
    k, c = w * w, 2 * damping * w
    x = v = 0.0
    path = [0.0]
    while len(path) < MAX_SAMPLES:
        v += (k * (1.0 - x) - c * v) * STEP_S
        x += v * STEP_S
        if abs(1.0 - x) < 1e-3 and abs(v) < 1e-2:
            break
        path.append(x)
    return css_linear(path, samples)

table = json.load(open(sys.argv[1] + "/src/mars-shell/ui/feels.json"))
bad = 0
for name, f in table["springs"].items():
    a = mars_theme_spring_easing((f["response"], f["damping"]))
    b = easing_from_feels_json(f["response"], f["damping"])
    bad += a != b
    print("same" if a == b else "DIFF", name, b[1], "ms")
print(bad, "differ")
