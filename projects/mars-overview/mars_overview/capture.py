"""Window pictures: grim -T captures one window by its toplevel id, even on a workspace that
isn't shown. Raw PPM (no PNG encode/decode), straight into textures."""

import subprocess
import time
from concurrent.futures import ThreadPoolExecutor, wait

from gi.repository import Gdk, GLib

from .config import WALLPAPER


def _grab(stable_id: str):
    try:
        out = subprocess.run(["grim", "-t", "ppm", "-T", stable_id, "-"], capture_output=True, timeout=3).stdout
    except (OSError, subprocess.TimeoutExpired):
        return None
    # P6\n<w> <h>\n255\n<rgb...>
    parts = out.split(b"\n", 3)
    if len(parts) < 4 or parts[0] != b"P6":
        return None
    w, h = map(int, parts[1].split())
    return w, h, parts[3]


def texture(raw) -> Gdk.Texture | None:
    if not raw:
        return None
    w, h, data = raw
    if len(data) < w * h * 3:
        return None
    return Gdk.MemoryTexture.new(w, h, Gdk.MemoryFormat.R8G8B8, GLib.Bytes.new(data), w * 3)


class Captures:
    """Capture the windows in `first` right away and the `rest` once those are done (they slow
    each other down: one alone ~35ms, six together ~160ms). collect() waits for `first` only;
    poll() picks up whatever else has finished since."""

    def __init__(self, first, rest=()):
        first = [w for w in first if w.stable_id]
        rest = [w for w in rest if w.stable_id]
        self.pool = ThreadPoolExecutor(max_workers=max(1, min(16, len(first) + len(rest))))
        self.first = {w.address: self.pool.submit(_grab, w.stable_id) for w in first}
        firsts = list(self.first.values())

        def after_first(stable_id):
            wait(firsts)
            return _grab(stable_id)
        self.pending = dict(self.first)
        self.pending.update({w.address: self.pool.submit(after_first, w.stable_id) for w in rest})
        self.pool.shutdown(wait=False)

    def collect(self, timeout: float) -> dict[str, Gdk.Texture | None]:
        end = time.monotonic() + timeout
        for fut in self.first.values():
            try:
                fut.result(timeout=max(0.0, end - time.monotonic()))
            except Exception:  # noqa: BLE001 - timeout: picked up later by poll()
                pass
        return self.poll()

    def poll(self) -> dict[str, Gdk.Texture | None]:
        done = {a: f for a, f in self.pending.items() if f.done()}
        for a in done:
            del self.pending[a]
        return {a: texture(f.result()) for a, f in done.items()}


def wallpaper() -> Gdk.Texture | None:
    try:
        return Gdk.Texture.new_from_filename(str(WALLPAPER))
    except GLib.Error:
        return None
