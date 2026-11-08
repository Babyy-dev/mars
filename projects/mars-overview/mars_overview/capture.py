"""Screen and window pictures with grim. `-T <stableId>` captures one window, even on a
workspace that isn't shown. Raw PPM into a file in XDG_RUNTIME_DIR (RAM), read in one go:
Python reads a 15MB pipe noticeably slower."""

import os
import subprocess
import tempfile
import threading
import time
from pathlib import Path

from gi.repository import Gdk, GLib
from PIL import Image

from .config import LIVE_CYCLE_S, WALLPAPER

RUN_DIR = Path(os.environ.get("XDG_RUNTIME_DIR") or tempfile.gettempdir())
THUMBS = RUN_DIR / "mars-overview"  # last picture of each window, between overviews (RAM, per login)
# Without our LD_PRELOAD (gtk4-layer-shell): with it, every grim would load GTK first (~15ms).
CHILD_ENV = {k: v for k, v in os.environ.items() if k != "LD_PRELOAD"}
_seq = iter(range(1 << 62))
_seq_lock = threading.Lock()


def grab(args, max_w=0):
    """(width, height, RGB bytes) from `grim <args>`, shrunk to max_w if wider; None on failure."""
    with _seq_lock:
        path = RUN_DIR / f"mars-overview-{os.getpid()}-{next(_seq)}.ppm"
    try:
        subprocess.run(["grim", "-t", "ppm", *args, str(path)], capture_output=True, timeout=3, env=CHILD_ENV)
        out = path.read_bytes()
    except (OSError, subprocess.TimeoutExpired):
        return None
    finally:
        path.unlink(missing_ok=True)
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
        img = Image.frombuffer("RGB", (w, h), data, "raw", "RGB", 0, 1).reduce(-(-w // max_w))
        w, h, data = img.width, img.height, img.tobytes()
    return w, h, data


def texture(raw) -> Gdk.Texture | None:
    if not raw:
        return None
    w, h, data = raw
    return Gdk.MemoryTexture.new(w, h, Gdk.MemoryFormat.R8G8B8, GLib.Bytes.new(data), w * 3)


def load_thumb(stable_id: str):
    try:
        with Image.open(THUMBS / f"{stable_id}.jpg") as img:
            img = img.convert("RGB")
            return img.width, img.height, img.tobytes()
    except (OSError, ValueError):
        return None


def save_thumb(stable_id: str, raw, max_w: int):
    w, h, data = raw
    img = Image.frombuffer("RGB", (w, h), data, "raw", "RGB", 0, 1)
    if w > max_w:
        img = img.reduce(-(-w // max_w))
    THUMBS.mkdir(mode=0o700, exist_ok=True)
    tmp = THUMBS / f".{stable_id}.jpg"
    img.save(tmp, quality=85)
    tmp.replace(THUMBS / f"{stable_id}.jpg")  # whole or not at all


def prune_thumbs(alive: set[str]):
    try:
        for f in THUMBS.glob("*.jpg"):
            if f.stem not in alive:
                f.unlink(missing_ok=True)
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


class Wallpaper:
    """The wallpaper texture, kept while running, reloaded when it changes."""

    def __init__(self):
        self.key = None
        self.texture = None

    def get(self) -> Gdk.Texture | None:
        try:
            st = WALLPAPER.stat()  # follows the symlink mars-theme points at the image
            key = (str(WALLPAPER.resolve()), st.st_mtime_ns, st.st_size)
        except OSError:
            return None
        if key != self.key:
            try:
                self.texture = Gdk.Texture.new_from_filename(str(WALLPAPER))
                self.key = key
            except GLib.Error:
                self.texture = None
        return self.texture
