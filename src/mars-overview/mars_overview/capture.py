"""Screen and window pictures with grim. `-T <stableId>` captures one window, even on a
workspace that isn't shown. Raw PPM into a file in XDG_RUNTIME_DIR (RAM), read in one go:
Python reads a 15MB pipe noticeably slower."""

import itertools
import os
import threading
import time

from gi.repository import Gdk, GLib

from .config import LIVE_CYCLE_S, WALLPAPER

# PIL and subprocess are imported where they're used, in worker threads while the overview
# is open: the app sits in the background between overviews and shouldn't carry them there
# (~1.4MB and ~0.5MB). subprocess costs that first grim ~1.5ms, against grim's ~35ms.

RUN_DIR = os.environ.get("XDG_RUNTIME_DIR") or "/tmp"
THUMBS = f"{RUN_DIR}/mars-overview"  # last picture of each window, between overviews (RAM, per login)
# Without our LD_PRELOAD (gtk4-layer-shell): with it, every grim would load GTK first (~15ms).
CHILD_ENV = {k: v for k, v in os.environ.items() if k != "LD_PRELOAD"}
_seq = itertools.count()  # next() on it is atomic: safe from the worker threads


def grab(args, max_w=0):
    """(width, height, RGB bytes) from `grim <args>`, shrunk to max_w if wider; None on failure."""
    import subprocess
    path = f"{RUN_DIR}/mars-overview-{os.getpid()}-{next(_seq)}.ppm"
    try:
        subprocess.run(["grim", "-t", "ppm", *args, path], capture_output=True, timeout=3, env=CHILD_ENV)
        with open(path, "rb") as f:
            out = f.read()
    except (OSError, subprocess.TimeoutExpired):
        return None
    finally:
        try:
            os.unlink(path)
        except OSError:
            pass
    # P6\n<w> <h>\n255\n<rgb...>
    parts = out.split(b"\n", 3)
    if len(parts) < 4 or parts[0] != b"P6":
        return None
    w, h = map(int, parts[1].split())
    data = parts[3]
    if len(data) < w * h * 3:
        return None
    if max_w and w > max_w:
        # Only ever shown small: shrink here (a worker thread) so there's less to upload to
        # the GPU. reduce() is a box filter, fast and clean for text.
        from PIL import Image
        img = Image.frombuffer("RGB", (w, h), data, "raw", "RGB", 0, 1).reduce(-(-w // max_w))
        w, h, data = img.width, img.height, img.tobytes()
    return w, h, data


def texture(raw) -> Gdk.Texture | None:
    if not raw:
        return None
    w, h, data = raw
    return Gdk.MemoryTexture.new(w, h, Gdk.MemoryFormat.R8G8B8, GLib.Bytes.new(data), w * 3)


def load_thumb(stable_id: str):
    from PIL import Image
    try:
        with Image.open(f"{THUMBS}/{stable_id}.jpg") as img:
            img = img.convert("RGB")
            return img.width, img.height, img.tobytes()
    except (OSError, ValueError):
        return None


def save_thumb(stable_id: str, raw, max_w: int):
    from PIL import Image
    w, h, data = raw
    img = Image.frombuffer("RGB", (w, h), data, "raw", "RGB", 0, 1)
    if w > max_w:
        img = img.reduce(-(-w // max_w))
    os.makedirs(THUMBS, mode=0o700, exist_ok=True)
    tmp = f"{THUMBS}/.{stable_id}.jpg"
    img.save(tmp, "JPEG", quality=85)
    os.replace(tmp, f"{THUMBS}/{stable_id}.jpg")  # whole or not at all


def drop_orphans():
    """grab()'s files of processes that ended mid-capture (killed, crashed, or this one
    before a respawn: same pid, but nothing of it runs any more). 16MB each, in RAM."""
    for name in os.listdir(RUN_DIR):
        if name.startswith("mars-overview-") and name.endswith(".ppm"):
            pid = name.split("-")[2]
            if pid == str(os.getpid()) or not os.path.exists(f"/proc/{pid}"):
                try:
                    os.unlink(f"{RUN_DIR}/{name}")
                except OSError:
                    pass


def prune_thumbs(alive: set[str]):
    try:
        for name in os.listdir(THUMBS):
            if name.endswith(".jpg") and not name.startswith(".") and name[:-4] not in alive:
                os.unlink(f"{THUMBS}/{name}")
    except OSError:
        pass


class Live(threading.Thread):
    """While the overview is open: capture its windows with grim, one at a time (they slow
    each other down). Every window once (fresh pictures, and thumbnails for next time), then
    the ones in `loop` again and again, each about every LIVE_CYCLE_S: the current
    workspace's when the GPU helper (gpu.py) can't do them. Pictures go to
    deliver(address, raw) on the main loop."""

    def __init__(self, deliver, thumb_w: int):
        super().__init__(daemon=True)
        self.deliver = deliver
        self.thumb_w = thumb_w
        self.jobs = []        # [(address, stable_id, max_w)], replaced whole by set_jobs
        self.loop = set()     # addresses to keep refreshing after the first pass
        self.stop = threading.Event()
        self.saved = set()

    def set_jobs(self, jobs, loop=None):
        self.jobs = list(jobs)
        if loop is not None:
            self.loop = set(loop)

    def run(self):
        first = True
        while not self.stop.is_set():
            start = time.monotonic()
            jobs = self.jobs if first else [j for j in self.jobs if j[0] in self.loop]
            first = False
            if not jobs:
                self.stop.wait(LIVE_CYCLE_S)
                continue
            for address, stable_id, max_w in jobs:
                if self.stop.is_set():
                    return
                raw = grab(["-T", stable_id], max_w)
                if not raw or self.stop.is_set():
                    continue
                GLib.idle_add(self.deliver, address, raw)
                if stable_id not in self.saved:
                    self.saved.add(stable_id)
                    try:
                        save_thumb(stable_id, raw, self.thumb_w)
                    except OSError:
                        pass
            self.stop.wait(max(0.05, LIVE_CYCLE_S - (time.monotonic() - start)))


def wallpaper() -> Gdk.Texture | None:
    """Loaded for each overview, in a worker thread alongside the screen capture (both ~35ms),
    and dropped with it: kept between overviews it was 15MB of the background footprint.
    GdkTexture loading is threadsafe."""
    try:
        return Gdk.Texture.new_from_filename(WALLPAPER)
    except GLib.Error:
        return None
