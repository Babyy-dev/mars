import json, os, re, subprocess, sys, tempfile

from PIL import Image

SHAPES = [(240, 100, 24), (240, 100, 12), (120, 32, 10), (80, 24, 6), (100, 40, 16), (140, 36, 18), (48, 48, 24)]
MOST_APART_PX = 1.0

ui = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
build_file = open(os.path.join(ui, "CMakeLists.txt")).read()
corners_file = open(os.path.join(ui, "../../../theme/corners.toml")).read()
power = re.search(r"^power = ([0-9.]+)$", corners_file, re.M).group(1)
shape = re.search(r"set\(corner_shape ([^)]*)\)", build_file).group(1).replace("${corner_power}", power)
defines = ["-D" + define for define in shape.split()]
scratch_folder = tempfile.TemporaryDirectory(prefix="cornercheck-", dir=os.path.expanduser("~/.cache/mars"))
scratch = scratch_folder.name


def cpu_insets():
    checker = os.path.join(scratch, "cornercheck")
    subprocess.run(["c++", "-O2", "-std=c++20", *defines, "-I" + os.path.join(ui, "src"), os.path.join(ui, "tests/cornercheck.cpp"),
                    os.path.join(ui, "src/design/cornermath.cpp"), "-o", checker], check=True)
    given = "".join(f"{w} {h} {r}\n" for w, h, r in SHAPES)
    printed = subprocess.run([checker], input=given, capture_output=True, text=True, check=True).stdout
    return [[float(inset) for inset in line.split()] for line in printed.splitlines()]


def gpu_insets():
    shader = os.path.join(scratch, "round.qsb")
    subprocess.run(["/usr/lib/qt6/bin/qsb", "--glsl", "150", *defines, "-o", shader, os.path.join(ui, "shaders/round.frag")], check=True)
    picture = os.path.join(scratch, "shapes.png")
    offscreen = dict(os.environ, QT_QPA_PLATFORM="offscreen", QT_QUICK_BACKEND="rhi", QSG_RHI_BACKEND="opengl")
    subprocess.run(["qml6", os.path.join(ui, "tests/cornercheck.qml"), "--", json.dumps(SHAPES), shader, picture],
                   env=offscreen, check=True, stdin=subprocess.DEVNULL)
    alpha = Image.open(picture).getchannel("A")
    insets, top = [], 0
    for width, height, radius in SHAPES:
        rows = [sum(1 - alpha.getpixel((x, top + row)) / 255 for x in range(radius)) for row in range(radius)]
        insets.append(rows)
        top += height
    return insets


wrong = 0
for shape, cpu, gpu in zip(SHAPES, cpu_insets(), gpu_insets()):
    apart = max(abs(c - g) for c, g in zip(cpu, gpu))
    if apart > MOST_APART_PX:
        wrong += 1
        print(f"DIFF {shape}: rows {apart:.2f} px apart\n  cpu {cpu}\n  gpu {[round(g, 3) for g in gpu]}")
print(f"{len(SHAPES)} shapes, {wrong} differ")
sys.exit(1 if wrong else 0)
