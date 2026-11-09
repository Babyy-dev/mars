"""Live pictures of the current workspace's windows at their own frame rate, from
mars-overview-capture (../capture): the compositor copies each new frame of a window into
a GPU buffer, which GTK shows as a dmabuf texture. No pixels pass through the CPU, and a
window that doesn't change costs nothing. Runs only while the overview is open.

Each buffer's fds arrive once; then every frame names the buffer it's in. GTK keeps a
texture until it's done drawing it; its destroy callback hands the buffer back."""

import os
import socket
import struct
from types import SimpleNamespace

from gi.repository import Gdk, GLib

from . import config
from .capture import CHILD_ENV

HELPER = os.path.join(os.path.dirname(os.path.dirname(os.path.realpath(__file__))),
                      "capture/build/mars-overview-capture")
MSG = struct.Struct("<8IQ8I")   # struct msg in mars-overview-capture.c
REPLY = struct.Struct("<3I")    # struct reply
BUFFER, FRAME, GONE, DROP = 1, 2, 3, 4
RELEASE = 1


class Buf(SimpleNamespace):
    """One GPU buffer: width, height, fourcc, modifier; strides, offsets, fds per plane;
    lent: a texture of it is alive; dropped: the helper let go of it (resized, or done), so
    it's closed once not lent. (A SimpleNamespace: see hypr.Window.)"""


class GpuLive:
    @staticmethod
    def available() -> bool:
        return os.path.isfile(HELPER) and os.access(HELPER, os.X_OK)

    def __init__(self, windows, deliver, on_gone, fps=config.LIVE_FPS):
        """windows: [(address, stable_id)]. deliver(address, texture) for each new frame;
        on_gone(address) when a window can't be captured this way (closed, no format...)."""
        self.addresses = [a for a, _ in windows]
        self.deliver, self.on_gone = deliver, on_gone
        self.min_gap_s = 1 / fps
        self.bufs: dict[tuple[int, int], Buf] = {}
        self.closed = False
        self.last_shown: dict[int, float] = {}  # window -> when its last frame went to GTK
        self.held: dict[int, int] = {}          # window -> a frame waiting for its turn (fps)
        import subprocess  # only while open: see capture.grab
        parent, child = socket.socketpair(socket.AF_UNIX, socket.SOCK_SEQPACKET)
        self.proc = subprocess.Popen([HELPER, str(child.fileno()), *[s for _, s in windows]],
                                     pass_fds=(child.fileno(),), env=CHILD_ENV, stdin=subprocess.DEVNULL)
        child.close()
        parent.setblocking(False)
        self.sock = parent
        GLib.child_watch_add(GLib.PRIORITY_DEFAULT, self.proc.pid, lambda *_: self.proc.poll())  # reap it
        self.watch = GLib.unix_fd_add_full(GLib.PRIORITY_DEFAULT, parent.fileno(),
                                           GLib.IOCondition.IN | GLib.IOCondition.HUP | GLib.IOCondition.ERR,
                                           self.on_readable)

    def on_readable(self, *_):
        while not self.closed:
            try:
                data, fds, _flags, _addr = socket.recv_fds(self.sock, MSG.size, 4)
            except BlockingIOError:
                return True
            except OSError:
                break
            if not data:
                break  # the helper exited
            typ, win, buf, w, h, fourcc, _n, _pad, mod, *rest = MSG.unpack(data)
            if typ == BUFFER:
                self.bufs[(win, buf)] = Buf(width=w, height=h, fourcc=fourcc, modifier=mod, strides=tuple(rest[:4]),
                                              offsets=tuple(rest[4:]), fds=list(fds), lent=False, dropped=False)
            elif typ == FRAME:
                self.pace(win, buf)
            elif typ == DROP:
                if b := self.bufs.get((win, buf)):
                    b.dropped = True
                    self.close_if_done(win, buf)
            elif typ == GONE and win < len(self.addresses):
                self.on_gone(self.addresses[win])
        self.watch = 0
        self.stop()
        return False

    def pace(self, win, buf):
        """At most `fps` frames a second per window: a frame that comes sooner waits for
        its turn (and the helper with it: it has no free buffer until then)."""
        wait_s = self.min_gap_s - (GLib.get_monotonic_time() / 1e6 - self.last_shown.get(win, 0))
        if wait_s <= 0:
            self.frame(win, buf)
            return
        if win in self.held:  # can't happen with two buffers, but never leak one
            self.release(win, self.held.pop(win))
        self.held[win] = buf
        GLib.timeout_add(max(1, int(wait_s * 1000)), self.show_held, win)

    def show_held(self, win):
        if (buf := self.held.pop(win, None)) is not None and not self.closed:
            self.frame(win, buf)
        return False

    def frame(self, win, buf):
        self.last_shown[win] = GLib.get_monotonic_time() / 1e6
        b = self.bufs.get((win, buf))
        if not b or win >= len(self.addresses):
            self.release(win, buf)
            return
        builder = Gdk.DmabufTextureBuilder()
        builder.set_display(Gdk.Display.get_default())
        builder.set_width(b.width)
        builder.set_height(b.height)
        builder.set_fourcc(b.fourcc)
        builder.set_modifier(b.modifier)
        builder.set_premultiplied(True)
        builder.set_n_planes(len(b.fds))
        for i, fd in enumerate(b.fds):
            builder.set_fd(i, fd)
            builder.set_stride(i, b.strides[i])
            builder.set_offset(i, b.offsets[i])
        try:
            # GTK wants non-NULL data with a destroy callback, but PyGObject neither passes
            # objects through nor hands the value back: the closure carries the ids, 1 is filler
            texture = builder.build(lambda _data, win=win, buf=buf: self.release(win, buf), 1)
        except GLib.Error as e:
            print(f"mars-overview: GTK can't show the live capture ({e.message}); using grim", flush=True)
            self.release(win, buf)
            self.on_gone(self.addresses[win])
            return
        if texture is None:
            self.release(win, buf)
            return
        b.lent = True
        self.deliver(self.addresses[win], texture)

    def release(self, win, buf):
        """GTK is done with this frame (its texture is gone): the helper may fill it again."""
        if b := self.bufs.get((win, buf)):
            b.lent = False
        if not self.closed:
            try:
                self.sock.send(REPLY.pack(RELEASE, win, buf))
            except OSError:
                pass
        self.close_if_done(win, buf)

    def close_if_done(self, win, buf):
        b = self.bufs.get((win, buf))
        if b and b.dropped and not b.lent:
            for fd in b.fds:
                os.close(fd)
            del self.bufs[(win, buf)]

    def stop(self):
        """Overview closed: the helper exits as its socket closes. Buffers GTK still shows are
        closed when their textures go (release)."""
        if self.closed:
            return
        self.closed = True
        for win, buf in list(self.held.items()):
            self.release(win, buf)
        self.held.clear()
        if self.watch:
            GLib.source_remove(self.watch)
            self.watch = 0
        self.sock.close()
        for key, b in list(self.bufs.items()):
            b.dropped = True
            self.close_if_done(*key)
