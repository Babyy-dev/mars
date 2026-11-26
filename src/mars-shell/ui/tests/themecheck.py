import importlib.machinery, importlib.util, json, math, sys

root = sys.argv[1]
loader = importlib.machinery.SourceFileLoader("mars_theme", root + "/mars/.local/share/mars/bin/mars-theme")
spec = importlib.util.spec_from_loader("mars_theme", loader)
mars_theme = importlib.util.module_from_spec(spec)
loader.exec_module(mars_theme)

STEP_S = 0.001
MAX_SAMPLES = 5000


def reference_easing(response, damping, samples=40):
    w = 2 * math.pi / response
    k, c = w * w, 2 * damping * w
    value = speed = 0.0
    path = [0.0]
    while len(path) < MAX_SAMPLES:
        speed += (k * (1.0 - value) - c * speed) * STEP_S
        value += speed * STEP_S
        if abs(1.0 - value) < 1e-3 and abs(speed) < 1e-2:
            break
        path.append(value)
    path.append(1.0)
    last = len(path) - 1
    points = [path[round(i * last / samples)] for i in range(samples + 1)]
    return "linear(" + ", ".join(f"{v:.3f}".rstrip("0").rstrip(".") or "0" for v in points) + ")", last


table = json.load(open(root + "/src/mars-shell/ui/feels.json"))
bad = 0
for name, f in table["springs"].items():
    a = reference_easing(f["response"], f["damping"])
    b = mars_theme.spring_easing(f["response"], f["damping"])
    bad += a != b
    print("same" if a == b else "DIFF", name, b[1], "ms")
print(bad, "differ")
sys.exit(1 if bad else 0)
