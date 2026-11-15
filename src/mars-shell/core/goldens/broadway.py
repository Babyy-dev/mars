import atexit
import importlib
import os
import subprocess
import tempfile
import time

_dir = tempfile.mkdtemp(prefix="mars-goldens-broadway-")
_display = 40 + os.getpid() % 50
_proc = subprocess.Popen(["gtk4-broadwayd", "--address", "127.0.0.1", "--port", str(19000 + _display), f":{_display}"],
                         env=dict(os.environ, XDG_RUNTIME_DIR=_dir), stdout=subprocess.DEVNULL,
                         stderr=subprocess.DEVNULL)


def _stop():
    _proc.terminate()
    _proc.wait()
    for name in os.listdir(_dir):
        os.unlink(os.path.join(_dir, name))
    os.rmdir(_dir)


atexit.register(_stop)
for _ in range(100):
    if any(n.startswith("broadway") for n in os.listdir(_dir)):
        break
    time.sleep(0.05)
os.environ.update(XDG_RUNTIME_DIR=_dir, GDK_BACKEND="broadway", BROADWAY_DISPLAY=f":{_display}")
os.environ.pop("WAYLAND_DISPLAY", None)
os.environ.pop("DISPLAY", None)

gi = importlib.import_module("gi")
gi.require_version("Gtk", "4.0")
Gtk = importlib.import_module("gi.repository.Gtk")

assert Gtk.init_check(), "no broadway display"
