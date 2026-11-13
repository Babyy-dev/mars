"""The wave: the seek line doubles as a visualizer, like One UI's media player, soft hills
rising from the played part of it with the music. The panel draws it with GSK
(seek.Wave), the lock screen with cairo (lockdraw.draw_hills); both get the levels from
Cava and the shapes from hills().

cava hears all audio (a player doesn't share its own), and runs only while the music
does and something showing the wave is open.
"""

import functools
import math
import re
import shutil
import subprocess
import threading
import time

from .common import RUNTIME, log

ALPHA = 0.7
STEP = 2        # px between the points of a hill's outline
# One hill per cava band: (centre, width) as fractions of the line, and how fast it
# drifts sideways. Bass in the middle, where the line lets it stand tallest.
HILLS = ((0.50, 0.13, 0.31), (0.34, 0.10, 0.43), (0.65, 0.10, 0.37),
         (0.22, 0.08, 0.53), (0.79, 0.08, 0.47))
DRIFT = 0.07    # how far (fraction of the line) a hill wanders
RISE, FALL = 18.0, 6.0  # 1/s; hills jump up to a beat and sink back slower
CAVA_CONFIG = RUNTIME / "mars-media-cava.conf"
CAVA = f"""[general]
bars = {len(HILLS)}
framerate = 20
[input]
method = pipewire
source = auto
[output]
method = raw
raw_target = /dev/stdout
data_format = ascii
channels = mono
ascii_max_range = 1000
bar_delimiter = 59
frame_delimiter = 10
"""


def spawn_cava() -> subprocess.Popen | None:
    """cava, printing one line of band levels (0..1000) per frame. If we die first, its
    next write hits a closed pipe and SIGPIPE takes it down too."""
    if not shutil.which("cava"):
        return None
    try:
        CAVA_CONFIG.write_text(CAVA)
        return subprocess.Popen(["cava", "-p", str(CAVA_CONFIG)], stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL)
    except OSError as e:
        log(f"cava: {e}")
        return None


class Cava:
    """The music's band levels, 0..1 each, eased: they jump up to a beat and sink back
    slower, and sink to nothing once cava stops."""

    def __init__(self):
        self.proc = None
        self.targets = [0.0] * len(HILLS)
        self.levels = [0.0] * len(HILLS)

    def run(self, on: bool) -> None:
        """Start cava (on), or stop it and let the levels sink."""
        if on == bool(self.proc):
            return
        if on:
            self.proc = spawn_cava()
            if self.proc:
                threading.Thread(target=self.read, args=(self.proc,), daemon=True).start()
        else:
            proc, self.proc = self.proc, None
            self.targets = [0.0] * len(HILLS)
            if proc and proc.poll() is None:
                proc.terminate()

    def read(self, proc: subprocess.Popen) -> None:
        for line in proc.stdout:
            bands = re.findall(rb"\d+", line)
            if len(bands) == len(HILLS) and proc is self.proc:
                # a power under 1 lifts the quiet bands; the loud ones already fill it
                self.targets = [(min(int(v), 1000) / 1000) ** 0.65 for v in bands]
        proc.wait()  # reap it, whoever stopped it

    def step(self, dt: float) -> bool:
        """Ease the levels dt seconds on; False once cava is off and they're flat."""
        for i, level in enumerate(self.levels):
            target = self.targets[i] if self.proc else 0.0
            rate = RISE if target > level else FALL
            self.levels[i] = level + (target - level) * min(1.0, rate * dt)
        if not self.proc and max(self.levels) < 1e-3:
            self.levels = [0.0] * len(HILLS)
            return False
        return True

    def flat(self) -> bool:
        return max(self.levels) < 1e-3


@functools.lru_cache(maxsize=8)
def taper(steps: int) -> tuple[float, ...]:
    """The wave's envelope over `steps` steps: flat at both ends, full mid-way."""
    return tuple(max(0.0, math.sin(math.pi * k / steps)) ** 1.2 for k in range(steps + 1))


def hills(x0: float, span: float, base: float, height: float, levels, reach: float | None = None):
    """The hills over the line x0..x0+span at y=base, as (band, [(x, y), ...]) outlines
    closed along the line. reach: the width their sizes follow (default span), so a
    short played part gets few low hills rather than spikes squeezed into it."""
    if span < 2 or max(levels, default=0) < 1e-3:
        return
    t = time.monotonic()
    reach = reach or span
    steps = max(2, int(span / STEP))
    dx = span / steps
    envelope = taper(steps)
    for i, ((centre, sigma, speed), level) in enumerate(zip(HILLS, levels)):
        if level < 1e-3:
            continue
        c = (centre + DRIFT * math.sin(t * speed + i * 1.7)) * span
        sd = sigma * reach * (1 + 0.15 * math.sin(t * speed * 1.3 + i))
        # past 3 sd a hill is flat on the line: outline only where it rises
        lo, hi = max(0, int((c - 3 * sd) / dx)), min(steps, int((c + 3 * sd) / dx) + 1)
        if lo >= hi:
            continue
        amp, inv = level * height, 1 / sd
        points = [(x0 + lo * dx, base)]
        for k in range(lo, hi + 1):
            u = (k * dx - c) * inv
            points.append((x0 + k * dx, base - amp * math.exp(-0.5 * u * u) * envelope[k]))
        points.append((x0 + hi * dx, base))
        yield i, points
