"""Hyprland: queries over its request socket, and its event socket followed on the main
loop (no hyprctl processes, no polling). The bar and the launcher use it. No GTK."""

import json
import os
import socket
import sys
from pathlib import Path

from gi.repository import Gio, GLib

RETRY_MS = 2000  # the event socket closed (Hyprland restarting): try again after this


def log(msg: str) -> None:
    print(f"mars-shell: hyprland: {msg}", file=sys.stderr, flush=True)


def socket_dir() -> Path:
    return (Path(os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")) / "hypr"
            / os.environ.get("HYPRLAND_INSTANCE_SIGNATURE", ""))


def request(cmd: str) -> str:
    """A request's reply (~0.3 ms: fine on the main loop)."""
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM | socket.SOCK_CLOEXEC) as s:
        s.settimeout(0.5)
        s.connect(str(socket_dir() / ".socket.sock"))
        s.sendall(cmd.encode())
        chunks = []
        while chunk := s.recv(65536):
            chunks.append(chunk)
    return b"".join(chunks).decode(errors="replace")


def query(what: str):
    """A query's JSON (workspaces, monitors, ...), or None if Hyprland didn't answer."""
    try:
        return json.loads(request(f"j/{what}"))
    except (OSError, ValueError) as e:
        log(f"{what}: {e}")
        return None


def dispatch(lua: str) -> None:
    """A dispatcher, in Lua (Hyprland 0.57+): "hl.dsp.focus({ workspace = '3' })"."""
    try:
        request(f"dispatch {lua}")
    except OSError as e:
        log(f"dispatch: {e}")


def eval(lua: str) -> None:
    """Lua run in Hyprland's config state (Hyprland 0.57+), as `hyprctl eval` does."""
    try:
        reply = request(f"eval {lua}")
        if reply.strip() != "ok":
            log(f"eval: {reply.strip()}")
    except OSError as e:
        log(f"eval: {e}")


class Events:
    """Hyprland's event socket (socket2): on_event(name, data) for each line, on the main
    loop. Reconnects if Hyprland goes away and comes back."""

    def __init__(self, on_event):
        self.on_event = on_event
        self.conn = None
        self.stream = None
        self.cancel = None
        self.connect()

    def connect(self) -> bool:
        self.cancel = Gio.Cancellable()
        address = Gio.UnixSocketAddress.new(str(socket_dir() / ".socket2.sock"))
        Gio.SocketClient().connect_async(address, self.cancel, self.connected, None)
        return GLib.SOURCE_REMOVE

    def connected(self, client, result, _data):
        try:
            self.conn = client.connect_finish(result)
        except GLib.Error as e:
            if not e.matches(Gio.io_error_quark(), Gio.IOErrorEnum.CANCELLED):
                log(f"events: {e.message}")
                GLib.timeout_add(RETRY_MS, self.connect)
            return
        self.stream = Gio.DataInputStream.new(self.conn.get_input_stream())
        self.on_event("connected", "")
        self.read()

    def read(self) -> None:
        self.stream.read_line_async(GLib.PRIORITY_DEFAULT, self.cancel, self.got_line, None)

    def got_line(self, stream, result, _data):
        try:
            line, _length = stream.read_line_finish_utf8(result)
        except GLib.Error as e:
            if e.matches(Gio.io_error_quark(), Gio.IOErrorEnum.CANCELLED):
                return
            line = None
        if line is None:  # closed
            self.conn = self.stream = None
            GLib.timeout_add(RETRY_MS, self.connect)
            return
        name, _, data = line.partition(">>")
        try:
            self.on_event(name, data)
        except Exception as e:  # one bad event mustn't stop the stream
            log(f"event {name}: {e!r}")
        self.read()

    def close(self) -> None:
        if self.cancel:
            self.cancel.cancel()
        if self.conn:
            self.conn.close()
        self.conn = self.stream = None


def window_of(title: str) -> str | None:
    """This process's own window titled `title`: its address, for set_prop()."""
    pid = os.getpid()
    for client in query("clients") or []:
        if client.get("pid") == pid and client.get("title") == title:
            return client.get("address")
    return None


def solid(address: str):
    """The window drawn fully opaque, whatever the window rules give it (a dash of see-
    through by default: over a photo or a video, the wallpaper would show through it) ->
    a function putting back what it had (Hyprland can set a window's property, not unset
    it: so it is set back to the values read here)."""
    props = ("opacity", "opacity_inactive")
    had = {}
    for prop in props:
        try:
            had[prop] = float(request(f"getprop address:{address} {prop}").strip())
        except (OSError, ValueError):
            continue
        dispatch(f"hl.dsp.window.set_prop({{ prop = '{prop}', value = '1', window = 'address:{address}' }})")

    def back() -> None:
        for prop, value in had.items():
            dispatch(f"hl.dsp.window.set_prop({{ prop = '{prop}', value = '{value}', window = 'address:{address}' }})")
    return back
