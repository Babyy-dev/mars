"""mars-shell: the one resident process the panels live in.

  toggle|open|close PANEL [ARGS...]   a panel (see PANELS)
  send PANEL [ARGS...]                a command for the panel itself (Panel.on_command:
                                      the OSD's "volume up"), built if it isn't yet
  ping                                nothing (is it there?)
  --daemon                            start with nothing open (autostart.lua)

Messages come as NUL-separated words on a datagram socket ($XDG_RUNTIME_DIR/
mars-shell.sock; mars-shell-send writes one in ~1 ms), or as the command line of a
second `python3 -m mars_shell` (GApplication hands that to this one).

Panels are built on their first open and stay built (panel.py says why); what a panel
only needs while open it drops on close, and the host then hands the freed memory back
to the system (gc + malloc_trim). The host itself never exits: Python and GTK already
running is what makes an open instant.

MARS_SHELL_DEBUG=1 prints how long each open takes, message to first frame.

Under systemd (mars-shell.service) it tells the watchdog it's alive every few seconds from
the main loop: a loop that hangs stops telling it, and systemd restarts the host.
"""

import ctypes
import gc
import importlib
import importlib.machinery
import importlib.util
import os
import socket
import sys
import time
import weakref
from pathlib import Path

import gi

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Gtk4LayerShell", "1.0")
from gi.repository import Gdk, Gio, GLib, Gtk  # noqa: E402

from . import css  # noqa: E402
from .shared import warm  # noqa: E402
from .shared.theme import COLORS_CSS, Theme  # noqa: E402

APP_ID = "dev.marsian.shell"
RUNTIME = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}")
SOCKET = RUNTIME / "mars-shell.sock"
PIDFILE = RUNTIME / "mars-shell.pid"
MARKS = RUNTIME / "mars-shell"  # <panel>.open while it shows (mars-power's daemon reads it)
DEBUG = bool(os.environ.get("MARS_SHELL_DEBUG"))

REPO = Path(__file__).resolve().parents[3]
BIN = REPO / "mars/.local/share/mars/bin"
# panel name -> "module:Class" (a panel in mars_shell/panels), or (script in BIN, Class)
# for one that hasn't moved into the package yet
PANELS = {
    "session": "mars_shell.panels.session:SessionPanel",
    "power": "mars_shell.panels.power.panel:PowerPanel",
    "clipboard": "mars_shell.panels.clipboard:ClipboardPanel",
    "emoji": "mars_shell.panels.emoji.panel:EmojiPanel",
    "wifi": "mars_shell.panels.wifi.panel:WifiPanel",
    "bluetooth": "mars_shell.panels.bluetooth.panel:BluetoothPanel",
    "sound": "mars_shell.panels.sound.panel:SoundPanel",
    "vpn": "mars_shell.panels.vpn.panel:VpnPanel",
    "osd": "mars_shell.panels.osd.panel:OsdPanel",
    "media": "mars_shell.panels.media.panel:MediaPanel",
    "notifications": "mars_shell.panels.notifications.panel:NotificationsPanel",
    "polkit": "mars_shell.panels.polkit.panel:PolkitPanel",
    "bar": "mars_shell.panels.bar.panel:BarPanel",
    "setup": "mars_shell.panels.setup:SetupPanel",
    "launcher": "mars_shell.panels.launcher.panel:LauncherPanel",
    "calendar": "mars_shell.panels.calendar.panel:CalendarPanel",
    "dictate": "mars_shell.panels.dictate.panel:DictatePanel",
    "dictation": "mars_shell.panels.dictate.window:DictationWindow",
    "claude": "mars_shell.panels.claude.panel:ClaudePanel",
    "inbox": "mars_shell.panels.inbox.panel:InboxPanel",
    "messages": "mars_shell.panels.inbox.window:InboxWindow",
}

# built at startup, hidden, because their first show must be instant too (a key's pop-up);
# the bar first, and it shows itself
PRELOAD = ("bar", "osd", "dictate", "emoji", "notifications", "polkit", "launcher")

try:
    _malloc_trim = ctypes.CDLL("libc.so.6").malloc_trim
except (OSError, AttributeError):
    _malloc_trim = None


def log(msg: str) -> None:
    print(f"mars-shell: {msg}", file=sys.stderr, flush=True)


class Host(Gtk.Application):
    def __init__(self):
        super().__init__(application_id=APP_ID, flags=Gio.ApplicationFlags.HANDLES_COMMAND_LINE)
        self.theme = Theme()
        self.panels = {}     # name -> Panel, while loaded
        self.providers = {}  # name -> its scoped Gtk.CssProvider
        self.modules = {}    # script -> module (code stays imported; it's small)
        self.unload_timers = {}
        self.sock = None
        self.t_message = None
        self.trim = None  # a pending release_memory() after a close
        self.watchdog = None  # (socket, address) of systemd's notify socket, under the watchdog

    # ── lifecycle ──

    def do_startup(self):
        Gtk.Application.do_startup(self)
        self.hold()  # stay with nothing open
        self.theme.install()
        # mars-theme rewrote the colors: the bar is always showing, so follow at once (the
        # panels would otherwise only re-read them on their next open)
        self.colors_watch = Gio.File.new_for_path(str(COLORS_CSS)).monitor_file(Gio.FileMonitorFlags.WATCH_MOVES, None)
        self.colors_watch.connect("changed", lambda *_: self.theme.reload())
        self.listen()
        PIDFILE.write_text(f"{os.getpid()}\n")
        self.start_watchdog()
        GLib.idle_add(self.preload)
        warm.schedule(self)  # the GPU's first offscreen pictures, before an animation needs one

    def start_watchdog(self) -> None:
        """Tell systemd we're alive (from the main loop, so a hung loop stops saying it)
        at half its WatchdogSec. Outside systemd, nothing."""
        address = os.environ.pop("NOTIFY_SOCKET", None)  # (not for the programs panels start)
        usec = os.environ.pop("WATCHDOG_USEC", None)
        pid = os.environ.pop("WATCHDOG_PID", None)
        if not address or not usec or (pid and int(pid) != os.getpid()):
            return
        if address.startswith("@"):
            address = "\0" + address[1:]
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM | socket.SOCK_CLOEXEC)
        self.watchdog = (sock, address)
        self.tell_systemd("READY=1")
        GLib.timeout_add(max(500, int(usec) // 2000), self.tell_systemd, "WATCHDOG=1")

    def tell_systemd(self, message: str) -> bool:
        try:
            self.watchdog[0].sendto(message.encode(), self.watchdog[1])
        except OSError as e:
            log(f"watchdog: {e}")
        return GLib.SOURCE_CONTINUE

    def preload(self) -> bool:
        for name in PRELOAD:
            panel = self.panel(name)
            if panel is None:
                continue
            try:
                panel.ensure_built()
                panel.on_preload()
            except Exception as e:  # one broken panel mustn't keep the others from preloading
                log(f"preloading {name}: {e!r}")
        return GLib.SOURCE_REMOVE

    def do_shutdown(self):
        for path in (SOCKET, PIDFILE):
            try:
                if path != PIDFILE or path.read_text().strip() == str(os.getpid()):
                    path.unlink()
            except OSError:
                pass
        Gtk.Application.do_shutdown(self)

    def do_command_line(self, command_line) -> int:
        self.dispatch(command_line.get_arguments()[1:])
        return 0

    # ── messages ──

    def listen(self) -> None:
        try:
            SOCKET.unlink()  # one left by a host that died (GApplication made us the only one)
        except FileNotFoundError:
            pass
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM | socket.SOCK_CLOEXEC)
        self.sock.bind(str(SOCKET))
        self.sock.setblocking(False)
        GLib.io_add_watch(self.sock.fileno(), GLib.PRIORITY_HIGH, GLib.IOCondition.IN, self.on_socket)

    def on_socket(self, *_) -> bool:
        while True:
            try:
                data = self.sock.recv(4096)
            except BlockingIOError:
                return GLib.SOURCE_CONTINUE
            self.dispatch(data.decode(errors="replace").split("\0"))

    def dispatch(self, words: list[str]) -> None:
        self.t_message = time.monotonic()
        if not words or words[0] in ("--daemon", "ping"):
            return
        verb, rest = words[0], words[1:]
        if verb in ("toggle", "open", "close") and rest:
            panel = self.panel(rest[0])
            if panel is None:
                return
            args = rest[1:]
            if verb == "toggle":
                panel.toggle(args)
            elif verb == "open":
                panel.show(args)
            else:
                panel.hide()
            return
        if verb == "send" and rest:
            panel = self.panel(rest[0])
            if panel is not None:
                panel.on_command(rest[1:])
            return
        log(f"unknown message: {' '.join(words)}")

    # ── panels ──

    def panel(self, name: str):
        if name in self.panels:
            return self.panels[name]
        if name not in PANELS:
            log(f"no panel called {name!r}")
            return None
        where = PANELS[name]
        try:
            if isinstance(where, str):
                module_name, cls = where.split(":")
                module = importlib.import_module(module_name)
            else:
                script, cls = where
                module = self.modules.get(script) or self.load_module(script)
            panel = getattr(module, cls)(self)
        except Exception as e:  # a broken panel mustn't take the host down
            log(f"loading {name}: {e!r}")
            return None
        provider = Gtk.CssProvider()
        provider.load_from_string(css.scope(panel.css, name))
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_USER)
        self.providers[name] = provider
        self.panels[name] = panel
        return panel

    def load_module(self, script: str):
        """A panel still living in a bin/ script (not yet moved into mars_shell/panels)."""
        path = BIN / script
        loader = importlib.machinery.SourceFileLoader(f"mars_panel_{script.replace('-', '_')}", str(path))
        spec = importlib.util.spec_from_loader(loader.name, loader)
        module = importlib.util.module_from_spec(spec)
        sys.modules[loader.name] = module
        loader.exec_module(module)
        self.modules[script] = module
        return module

    def opened(self, panel) -> None:
        """A panel is showing: it stays loaded, and the theme is current."""
        timer = self.unload_timers.pop(panel.name, None)
        if timer:
            GLib.source_remove(timer)
        MARKS.mkdir(exist_ok=True)
        (MARKS / f"{panel.name}.open").touch()
        self.theme.reload()
        if DEBUG and self.t_message is not None:
            t0, self.t_message, name = self.t_message, None, panel.name
            clock = panel.win.get_frame_clock()

            def painted(clk):  # (holds the name only: holding the panel would keep it loaded)
                clk.disconnect(handler)
                log(f"{name}: first frame {1000 * (time.monotonic() - t0):.0f} ms after the message")
            if clock:
                handler = clock.connect("after-paint", painted)

    def closed(self, panel) -> None:
        (MARKS / f"{panel.name}.open").unlink(missing_ok=True)
        if self.trim is None:  # what the panel dropped on close goes back to the system
            self.trim = GLib.timeout_add(1500, self.trim_now)
        if panel.unload_after is not None and panel.name not in self.unload_timers:
            after = int(os.environ.get("MARS_SHELL_UNLOAD", panel.unload_after))  # (testing)
            self.unload_timers[panel.name] = GLib.timeout_add_seconds(after, self.unload, panel.name)

    def unload(self, name: str) -> bool:
        self.unload_timers.pop(name, None)
        panel = self.panels.get(name)
        if panel is None or panel.shown:
            return GLib.SOURCE_REMOVE
        panel.unload()
        del self.panels[name]
        Gtk.StyleContext.remove_provider_for_display(Gdk.Display.get_default(), self.providers.pop(name))
        alive = weakref.ref(panel)
        del panel
        # GTK finishes tearing a destroyed window down from the main loop: collect after that
        GLib.timeout_add(500, self.after_unload, name, alive)
        return GLib.SOURCE_REMOVE

    def after_unload(self, name: str, alive) -> bool:
        self.release_memory()
        if DEBUG:
            log(f"{name}: unloaded" + (" (but something still holds it)" if alive() else ""))
            if alive():
                for r in gc.get_referrers(alive()):
                    desc = type(r).__name__
                    if callable(r) and hasattr(r, "__qualname__"):
                        desc += f" {r.__qualname__}"
                    log(f"  held by {desc}")
        return GLib.SOURCE_REMOVE

    def trim_now(self) -> bool:
        self.trim = None
        if not any(p.shown for p in self.panels.values()):
            self.release_memory()
        return GLib.SOURCE_REMOVE

    @staticmethod
    def release_memory() -> None:
        """Hand freed memory back to the system: Python's cycles first, then glibc's free
        lists (it otherwise keeps them for reuse, and RSS stays high)."""
        gc.collect()
        if _malloc_trim:
            _malloc_trim(0)


def main(args: list[str]) -> int:
    # layer-shell is loaded and sys.path is set by now (the launcher sets both); keep them
    # out of what panels spawn: an app started from here (a terminal, an editor) would
    # otherwise hand them to everything it runs, long after the paths have moved
    os.environ.pop("LD_PRELOAD", None)
    os.environ.pop("PYTHONPATH", None)
    host = Host()
    return host.run([sys.argv[0], *args])
