"""Three-finger horizontal swipes, followed while they happen, so the workspace pill moves
with the fingers as Hyprland slides the workspaces (Hyprland only says which workspace
won once the fingers lift). No GTK.

It reads the touchpad through its own libinput (ctypes, libinput's path backend) from a
thread: the same library Hyprland reads it with (aquamarine passes libinput's
accelerated deltas), given the same pointer speed, so the distances are Hyprland's. The
device is read, not grabbed: Hyprland still gets everything. That needs the `input`
group (mars-overview's four-finger swipes need it too); without it, nothing follows and
the pill moves when the swipe ends, as before.

Following the fingers isn't enough: Hyprland's swipe has rules (it waits for 5 units of
travel to pick the axis, caps the distance at one workspace, locks the direction, stops
at an end), so Track replays them, update by update, as Hyprland 0.57's
CUnifiedWorkspaceSwipeGesture does: a raw sum of the deltas drifted from the screen
(back and forth past the cap, a swipe toward a workspace that isn't there).

Calls back on the GLib main loop:
  on_move(progress, toward)   progress 0..1 of the way to workspace `toward`
  on_end(target)              the fingers lifted: Hyprland goes to `target`, or (None)
                              stays where it was
"""

import ctypes
import json
import os
import select
import threading
from pathlib import Path

from gi.repository import GLib

from mars_shell.shared import hypr

from .sources import log

FINGERS = 3
SWIPE_BEGIN, SWIPE_UPDATE, SWIPE_END = 800, 801, 802  # enum libinput_event_type
RETRY_S = 30  # no touchpad (or no access to it): look again this often

OPEN = ctypes.CFUNCTYPE(ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_void_p)
CLOSE = ctypes.CFUNCTYPE(None, ctypes.c_int, ctypes.c_void_p)


class Interface(ctypes.Structure):
    _fields_ = [("open_restricted", OPEN), ("close_restricted", CLOSE)]


def load():
    lib = ctypes.CDLL("libinput.so.10")
    p, d, i = ctypes.c_void_p, ctypes.c_double, ctypes.c_int
    for name, res, args in (
            ("libinput_path_create_context", p, [ctypes.POINTER(Interface), p]),
            ("libinput_path_add_device", p, [p, ctypes.c_char_p]),
            ("libinput_get_fd", i, [p]), ("libinput_dispatch", i, [p]),
            ("libinput_get_event", p, [p]), ("libinput_event_get_type", i, [p]),
            ("libinput_event_destroy", None, [p]), ("libinput_event_get_gesture_event", p, [p]),
            ("libinput_event_gesture_get_finger_count", i, [p]),
            ("libinput_event_gesture_get_dx", d, [p]), ("libinput_event_gesture_get_dy", d, [p]),
            ("libinput_device_config_accel_set_speed", i, [p, d])):
        fn = getattr(lib, name)
        fn.restype, fn.argtypes = res, args
    return lib


def touchpad() -> str | None:
    for dev in sorted(Path("/sys/class/input").glob("event*")):
        try:
            if "touchpad" in (dev / "device/name").read_text().lower():
                return f"/dev/input/{dev.name}"
        except OSError:
            continue
    return None


def option(name: str, kind: str, default):
    """A Hyprland option's value (`hyprctl getoption`), or default."""
    try:
        return json.loads(hypr.request(f"j/getoption {name}")).get(kind, default)
    except (OSError, ValueError):
        return default


class Swipes:
    def __init__(self, on_move, on_end):
        self.on_move, self.on_end = on_move, on_end
        self.pending = None  # the latest progress, waiting for the main loop
        self.lock = threading.Lock()
        threading.Thread(target=self.run, name="bar-swipes", daemon=True).start()

    # ── the thread ──

    def run(self) -> None:
        try:
            lib = load()
        except OSError as e:
            log(f"swipes: {e}")
            return
        interface = Interface(OPEN(self.open_device), CLOSE(lambda fd, _data: os.close(fd)))
        self.interface = interface  # (ctypes callbacks must outlive the context)
        warned = False
        while True:
            path = touchpad()
            ctx = lib.libinput_path_create_context(ctypes.byref(interface), None) if path else None
            device = lib.libinput_path_add_device(ctx, path.encode()) if ctx else None
            if device:
                break
            if not warned:
                log(f"swipes: can't read the touchpad ({path or 'none found'}); the pill moves after a swipe")
                warned = True
            threading.Event().wait(RETRY_S)
        # the pointer speed Hyprland gives libinput (input:sensitivity), so distances match
        lib.libinput_device_config_accel_set_speed(device, max(-1.0, min(1.0, option("input:sensitivity", "float", 0.0))))
        fd = lib.libinput_get_fd(ctx)
        poller = select.poll()
        poller.register(fd, select.POLLIN)
        track = None
        while True:
            poller.poll()
            lib.libinput_dispatch(ctx)
            while ev := lib.libinput_get_event(ctx):
                kind = lib.libinput_event_get_type(ev)
                if kind in (SWIPE_BEGIN, SWIPE_UPDATE, SWIPE_END):
                    g = lib.libinput_event_get_gesture_event(ev)
                    if kind == SWIPE_BEGIN:
                        track = Track(lib.libinput_event_gesture_get_finger_count(g))
                    elif track and kind == SWIPE_UPDATE:
                        moved = track.update(lib.libinput_event_gesture_get_dx(g),
                                             lib.libinput_event_gesture_get_dy(g))
                        if moved:
                            self.post(moved)
                    elif track and kind == SWIPE_END:
                        if track.active:
                            GLib.idle_add(self.ended, track.end())
                        track = None
                lib.libinput_event_destroy(ev)

    @staticmethod
    def open_device(path, flags, _data) -> int:
        try:
            return os.open(path, flags | os.O_CLOEXEC)
        except OSError as e:
            return -e.errno

    def post(self, moved: tuple) -> None:
        """Hand the latest (progress, toward) to the main loop (one idle call however many
        come)."""
        with self.lock:
            idle = self.pending is None
            self.pending = moved
        if idle:
            GLib.idle_add(self.moved)

    # ── the main loop ──

    def moved(self) -> bool:
        with self.lock:
            moved, self.pending = self.pending, None
        if moved is not None:
            self.on_move(*moved)
        return GLib.SOURCE_REMOVE

    def ended(self, target) -> bool:
        with self.lock:
            self.pending = None  # (the end supersedes a move still waiting)
        self.on_end(target)
        return GLib.SOURCE_REMOVE


class Track:
    """One swipe, as Hyprland sees it: CTrackpadGestures picks the gesture once the
    fingers have gone 5 units, then CWorkspaceSwipeGesture and
    CUnifiedWorkspaceSwipeGesture::update() move m_delta, and endSegment() decides.
    (Runs on the reader thread; asks Hyprland for its options and workspaces once.)"""

    START = 5  # units of travel before Hyprland picks a gesture

    def __init__(self, fingers: int):
        self.fingers = fingers
        self.total_x = self.total_y = 0.0
        self.active = False
        self.failed = fingers != FINGERS
        self.delta = 0.0
        self.direction = 0  # the locked direction, once past the lock threshold
        self.speed = 0.0    # mean |change| per update (a fast swipe commits even if short)
        self.points = 0

    def begin(self) -> bool:
        o = lambda name, kind, default: option(f"gestures:workspace_swipe_{name}", kind, default)  # noqa: E731
        self.distance = max(1, o("distance", "int", 300))
        self.invert = o("invert", "bool", True)
        self.create_new = o("create_new", "bool", True)
        self.lock = o("direction_lock", "bool", True)
        self.lock_at = o("direction_lock_threshold", "int", 10)
        self.ratio = o("cancel_ratio", "float", 0.5)
        self.force = o("min_speed_to_force", "int", 30)
        use_r = o("use_r", "bool", False)
        monitors, workspaces = hypr.query("monitors") or [], hypr.query("workspaces") or []
        mon = next((m for m in monitors if m.get("focused")), None)
        if mon is None:
            return False
        self.begin_id = mon["activeWorkspace"]["id"]
        ids = sorted(w["id"] for w in workspaces if w["monitor"] == mon["name"] and w["id"] > 0)
        if self.begin_id not in ids or (len(ids) < 2 and not self.create_new):
            return False
        here = ids.index(self.begin_id)
        # "m-1" / "m+1": the workspaces before and after on this monitor, wrapping round
        self.left = self.begin_id - 1 if use_r else ids[here - 1]
        self.right = self.begin_id + 1 if use_r else ids[(here + 1) % len(ids)]
        self.begin_windows = next(w["windows"] for w in workspaces if w["id"] == self.begin_id)
        if self.left == self.begin_id and not self.create_new:
            return False
        return True

    def update(self, dx: float, dy: float):
        """(progress 0..1, toward) after one libinput update, or None if nothing to show."""
        if self.failed:
            return None
        if not self.active:
            self.total_x += dx
            self.total_y += dy
            if abs(self.total_x) < self.START and abs(self.total_y) < self.START:
                return None
            # the axis Hyprland picks: ours only if horizontal
            if abs(self.total_x) <= abs(self.total_y) or not self.begin():
                self.failed = True
                return None
            self.active = True
        new = self.delta + (-dx if self.invert else dx)
        self.speed = (self.speed * self.points + abs(self.delta - new)) / (self.points + 1)
        self.points += 1
        d = self.delta = max(-self.distance, min(self.distance, new))
        if ((self.left == self.begin_id and self.create_new and d < 0)
                or (d > 0 and self.begin_windows == 0 and self.right <= self.begin_id)
                or (d < 0 and self.begin_id <= self.left)):
            self.delta = 0.0  # an end: there's nothing that way
            return 0.0, self.begin_id
        if d > 0 and self.right < self.begin_id and not self.create_new:
            self.delta = 0.0  # past the last, and no new ones
            return 0.0, self.begin_id
        if self.lock:
            sign = -1 if d < 0 else 1
            if self.direction and self.direction != sign:
                self.delta = 0.0
            elif not self.direction and abs(d) > self.lock_at:
                self.direction = sign
        return abs(self.delta) / self.distance, self.toward()

    def toward(self) -> int:
        if self.delta < 0:
            return self.left
        # past the last workspace (m+1 wrapped round), a new one: "r+1"
        return self.begin_id + 1 if self.right <= self.begin_id and self.create_new else self.right

    def end(self):
        """The workspace Hyprland ends on (endSegment), or None if it stays."""
        d = abs(self.delta)
        if (d < self.distance * self.ratio and (self.force == 0 or self.speed < self.force)) or d < 2:
            return None
        return self.toward()
