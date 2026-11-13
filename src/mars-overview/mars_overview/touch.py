"""Four-finger vertical swipes, read from the touchpad itself while they happen.

Hyprland's gesture binds only fire once a swipe is over; following the fingers needs the
raw touch events. This reads the touchpad's evdev device (you're in the `input` group),
without grabbing it, so Hyprland still gets everything. A thread blocks on read(), which
costs nothing while the touchpad isn't touched; with fewer than four fingers down it only
looks for "four fingers down" in each batch of events (one bytes.find), so ordinary pointer
use costs next to nothing too.

Calls back (on the GLib main loop):
  on_begin(dy)       four fingers moved mostly vertically past DIRECTION_MM; dy: mm, up > 0
  on_update(dy)      mm moved up since the fingers landed (down is negative)
  on_end(dy, vy)     a finger lifted; vy: mm/s up over the last moments
"""

import fcntl
import os
import struct
import threading
import time

from gi.repository import GLib

EVENT = struct.Struct("llHHi")  # struct input_event on 64-bit: timeval, type, code, value
EV_SYN, EV_KEY, EV_ABS = 0, 1, 3
BTN_TOOL_QUADTAP = 0x14F
ABS_MT_SLOT, ABS_MT_POSITION_X, ABS_MT_POSITION_Y, ABS_MT_TRACKING_ID = 0x2F, 0x35, 0x36, 0x39
DIRECTION_MM = 3.0   # how far before deciding it's a vertical swipe (and not ours otherwise)
VELOCITY_S = 0.08    # release speed: measured over this much of the end of the swipe
RETRY_S = 30         # no touchpad (yet): look again this often
# The type, code and value of "four fingers down", as they sit at the end of an event
QUAD_DOWN = struct.pack("HHi", EV_KEY, BTN_TOOL_QUADTAP, 1)
QUAD_AT = EVENT.size - len(QUAD_DOWN)


def _ioc_read(nr, size):
    return (2 << 30) | (size << 16) | (ord("E") << 8) | nr


def find_quad_down(data: bytes) -> int:
    """Offset of the "four fingers down" event in data, or -1."""
    i = data.find(QUAD_DOWN)
    while i >= 0 and (i - QUAD_AT) % EVENT.size:  # only where an event's tail really is
        i = data.find(QUAD_DOWN, i + 1)
    return i - QUAD_AT if i >= 0 else -1


def fingers_now(fd) -> tuple[dict[int, list], int] | None:
    """The fingers on the touchpad right now ({slot: [x, y]}, current slot), straight from
    the kernel (EVIOCGMTSLOTS): the events that put them there were skipped. None if the
    device can't say (not a real one)."""
    try:
        n = struct.unpack("6i", fcntl.ioctl(fd, _ioc_read(0x40 + ABS_MT_SLOT, 24), bytes(24)))
        slot, count = n[0], n[2] + 1
        values = {}
        for code in (ABS_MT_TRACKING_ID, ABS_MT_POSITION_X, ABS_MT_POSITION_Y):
            buf = struct.pack("I", code) + bytes(4 * count)
            values[code] = struct.unpack(f"I{count}i", fcntl.ioctl(fd, _ioc_read(0x0A, len(buf)), buf))[1:]
    except OSError:
        return None
    slots = {i: [values[ABS_MT_POSITION_X][i], values[ABS_MT_POSITION_Y][i]]
             for i in range(count) if values[ABS_MT_TRACKING_ID][i] >= 0}
    return slots, slot


def find_touchpad() -> tuple[str, float, float] | None:
    """(device path, x units per mm, y units per mm) of the first touchpad that reports four
    fingers, or None."""
    for dev in sorted(d for d in os.listdir("/sys/class/input") if d.startswith("event")):
        try:
            with open(f"/sys/class/input/{dev}/device/name") as f:
                name = f.read()
        except OSError:
            continue
        if "touchpad" not in name.lower():
            continue
        path = f"/dev/input/{dev}"
        try:
            fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK)
        except OSError:
            continue
        try:
            keys = fcntl.ioctl(fd, _ioc_read(0x20 + EV_KEY, 96), bytes(96))
            if not keys[BTN_TOOL_QUADTAP // 8] & (1 << BTN_TOOL_QUADTAP % 8):
                continue
            res = []
            for code in (ABS_MT_POSITION_X, ABS_MT_POSITION_Y):
                info = struct.unpack("6i", fcntl.ioctl(fd, _ioc_read(0x40 + code, 24), bytes(24)))
                res.append(info[5] or 1)  # units per mm
            return path, res[0], res[1]
        except OSError:
            continue
        finally:
            os.close(fd)
    return None


class Swipes(threading.Thread):
    def __init__(self, on_begin, on_update, on_end):
        super().__init__(daemon=True, name="mars-overview-touch")
        self.on_begin, self.on_update, self.on_end = on_begin, on_update, on_end

    def run(self):
        while True:
            found = find_touchpad()
            if found:
                try:
                    self.read(*found)
                except OSError:
                    pass  # unplugged / resumed: look again
            time.sleep(RETRY_S)

    def read(self, path, xres, yres):
        slots: dict[int, list] = {}  # slot -> [x, y] while a finger is on it
        slot = 0
        four = False
        start = None        # (x, y) mm centroid where four fingers were first all down
        active = False      # direction decided: vertical, reported
        samples = []        # (time, dy) for the release speed
        with open(path, "rb", buffering=0) as f:
            while True:
                data = f.read(EVENT.size * 64)
                if not data:
                    raise OSError("touchpad gone")
                if not four:
                    # Fewer than four fingers: nothing of ours unless four just landed.
                    i = find_quad_down(data)
                    if i < 0:
                        continue
                    now = fingers_now(f.fileno())
                    if now is not None:  # who's down and where, then the rest of the batch
                        slots, slot = now
                        data = data[i:]
                for _s, _us, typ, code, value in EVENT.iter_unpack(data[:len(data) - len(data) % EVENT.size]):
                    if typ == EV_ABS:
                        if code == ABS_MT_SLOT:
                            slot = value
                        elif code == ABS_MT_TRACKING_ID:
                            if value < 0:
                                slots.pop(slot, None)
                            else:
                                slots.setdefault(slot, [None, None])
                        elif code == ABS_MT_POSITION_X and slot in slots:
                            slots[slot][0] = value
                        elif code == ABS_MT_POSITION_Y and slot in slots:
                            slots[slot][1] = value
                    elif typ == EV_KEY and code == BTN_TOOL_QUADTAP:
                        four = value == 1
                        if not four:  # a finger lifted (or a fifth landed): the swipe is over
                            if active:
                                dy = samples[-1][1] if samples else 0.0
                                GLib.idle_add(self.on_end, dy, self.speed(samples))
                            start, active, samples = None, False, []
                    elif typ == EV_SYN and code == 0 and four:
                        pts = [p for p in slots.values() if None not in p]
                        if len(pts) < 4:
                            continue
                        cx = sum(p[0] for p in pts) / len(pts) / xres
                        cy = sum(p[1] for p in pts) / len(pts) / yres
                        if start is None:
                            start = (cx, cy)
                            continue
                        dx, dy = cx - start[0], start[1] - cy  # dy: up is positive
                        now = time.monotonic()
                        if not active:
                            if max(abs(dx), abs(dy)) < DIRECTION_MM:
                                continue
                            if abs(dy) <= abs(dx):  # sideways: someone else's gesture
                                start, four = None, False
                                continue
                            active = True
                            GLib.idle_add(self.on_begin, dy)
                        samples.append((now, dy))
                        samples = [s for s in samples if now - s[0] <= VELOCITY_S * 2]
                        GLib.idle_add(self.on_update, dy)

    @staticmethod
    def speed(samples) -> float:
        if len(samples) < 2:
            return 0.0
        end_t = samples[-1][0]
        recent = [s for s in samples if end_t - s[0] <= VELOCITY_S] or samples[-2:]
        if len(recent) < 2:
            recent = samples[-2:]
        (t0, y0), (t1, y1) = recent[0], recent[-1]
        return (y1 - y0) / (t1 - t0) if t1 > t0 else 0.0
