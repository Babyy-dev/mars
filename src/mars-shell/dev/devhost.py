"""A private mars-shell host for trying panels without touching the one you're using: its
own app id and socket, nothing preloaded, no keyboard on any layer (so it can never take
your typing), and every layer on the output named by MARS_DEV_OUTPUT (a headless one).
`dev` (beside this file) starts and stops it; see its header.

  python3 devhost.py --daemon          the host (needs LD_PRELOAD=libgtk4-layer-shell.so)
  python3 devhost.py send WORDS...     a message to it: open inbox, toggle wifi, ...
  python3 devhost.py send py CODE      run CODE inside it (`host` is the Host): a test's hands

By default it has no bar, so a panel hangs in its fallback corner (the inbox's feed, which
the bar owns, is started on its own so the call card can be tried). MARS_DEV_BAR=1 gives
it a real bar, on the dev output only."""
import os, socket, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
RUNTIME = Path(os.environ["XDG_RUNTIME_DIR"])
SOCK = RUNTIME / "mars-shell-dev.sock"
if len(sys.argv) > 1 and sys.argv[1] == "send":
    s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
    s.sendto("\0".join(sys.argv[2:]).encode(), str(SOCK))
    sys.exit(0)
from mars_shell import host
host.APP_ID = "dev.marsian.shell.dev"
host.SOCKET = SOCK
host.PIDFILE = RUNTIME / "mars-shell-dev.pid"
host.MARKS = RUNTIME / "mars-shell-dev"
host.PRELOAD = ()
from mars_shell.shared import window
from gi.repository import Gtk4LayerShell as LayerShell
window.KEYBOARD = {k: LayerShell.KeyboardMode.NONE for k in window.KEYBOARD}
_layer_window = window.layer_window
def layer_window(app, name, **kw):
    win = _layer_window(app, name, **kw)
    window.set_monitor(win, os.environ.get("MARS_DEV_OUTPUT"))
    return win
window.layer_window = layer_window
OUTPUT = os.environ.get("MARS_DEV_OUTPUT")
if os.environ.get("MARS_DEV_BAR"):
    # A real bar, on the dev output alone (one on every monitor would double yours), and
    # without what would act on your session from a second place: touchpad swipes (they
    # switch workspaces) and the lock screen's canvas (one client at a time).
    sys.modules["mars_shell.panels.media.lock"] = None
    from mars_shell.panels.bar import panel as bar_panel
    bar_panel.Swipes = lambda *_a, **_k: None
    _sync = bar_panel.BarPanel.sync_monitors
    def sync_monitors(self):
        from gi.repository import Gdk
        model = Gdk.Display.get_default().get_monitors()
        mine = [m for m in (model.get_item(i) for i in range(model.get_n_items())) if m.get_connector() == OUTPUT]
        for monitor in list(self.bars):
            if monitor not in mine:
                self.bars.pop(monitor).destroy()
        for monitor in mine:
            if monitor not in self.bars:
                bar = self.bars[monitor] = bar_panel.Bar(self, monitor)
                self.fill(bar)
                bar.win.set_visible(self.visible)
        self.win = next(iter(self.bars.values())).win if self.bars else None
        self.refresh_workspaces()
    bar_panel.BarPanel.sync_monitors = sync_monitors
    host.PRELOAD = ("bar",)
else:
    # no bar: the inbox's feed (the bar owns it, and it owns the call card) on its own
    class NoBar:
        def __init__(self, host): self.host = host
        def each(self, only): return []
    _preload = host.Host.preload
    def preload(self):  # (called from the host's startup, on the main loop)
        from mars_shell.panels.inbox.bar import Feed
        self.inbox_feed = Feed(NoBar(self))
        return _preload(self)
    host.Host.preload = preload
# `send py CODE`: run CODE in the host, with `host` in scope: a test's hands, for what a
# pointer would do (press a row's button, fill a field) on an output that has none
_dispatch = host.Host.dispatch
def dispatch(self, words):
    if len(words) >= 2 and words[0] == "py":
        try:
            exec(words[1], {"host": self})
        except Exception as e:
            host.log(f"py: {e!r}")
        return
    return _dispatch(self, words)
host.Host.dispatch = dispatch
sys.exit(host.main(sys.argv[1:]))
