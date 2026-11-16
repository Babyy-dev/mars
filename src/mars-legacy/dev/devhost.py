"""A private mars-shell host for trying panels without touching the one you're using: its
own app id and socket, nothing preloaded, no keyboard on any layer (so it can never take
your typing), and every layer on the output named by MARS_DEV_OUTPUT (a headless one).
`dev` (beside this file) starts and stops it; see its header.

  python3 devhost.py --daemon          the host (needs LD_PRELOAD=libgtk4-layer-shell.so)
  python3 devhost.py send WORDS...     a message to it: open inbox, toggle wifi, ...
  python3 devhost.py send py CODE      run CODE inside it (`host` is the Host): a test's hands

By default it has no bar, so a panel hangs in its fallback corner (the inbox's feed, which
the bar owns, is started on its own so the call card can be tried). MARS_DEV_BAR=1 gives
it a real bar, on the dev output only. Your real accounts are read-only from it (READ_ONLY):
only the stand-in daemon can be acted on."""
import os, socket, subprocess, sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
RUNTIME = Path(os.environ["XDG_RUNTIME_DIR"])
# MARS_DEV_ID=N: a second (third...) private host beside the first, with its own output,
# socket and app id (`dev` reads the same variable), so several can be tried at once
DEV = f"dev{os.environ.get('MARS_DEV_ID', '')}"
SOCK = RUNTIME / f"mars-shell-{DEV}.sock"
if len(sys.argv) > 1 and sys.argv[1] == "send":
    s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
    s.sendto("\0".join(sys.argv[2:]).encode(), str(SOCK))
    sys.exit(0)
# What would act on your session from here is only logged: power and lock (the session
# panel), typing into whatever has focus (an emoji pick, a snippet), the idle daemon.
# (Before the panels are imported, so every Popen and run goes through this.)
NEVER = {"wtype", "ydotool", "hyprlock", "hypridle", "mars-screen-lock", "mars-sleep", "loginctl"}
NEVER_SYSTEMCTL = {"poweroff", "reboot", "suspend", "hibernate", "hybrid-sleep", "suspend-then-hibernate",
                   "halt", "kexec", "soft-reboot"}
class GuardedPopen(subprocess.Popen):
    def __init__(self, args, *a, **kw):
        argv = [args] if isinstance(args, (str, bytes)) else list(args)
        words = [str(x) for x in argv]
        name = os.path.basename(words[0]) if words else ""
        if name in NEVER or (name == "systemctl" and NEVER_SYSTEMCTL & set(words)) \
                or (name == "hyprctl" and any("exit" in w for w in words[1:])) \
                or (name == "uwsm" and "stop" in words[1:]):  # (the session panel's Log out)
            print(f"dev host: kept {' '.join(words)!r} from your session", flush=True)
            args = ["true"]
        super().__init__(args, *a, **kw)
subprocess.Popen = GuardedPopen
from mars_shell import host
# An emoji pick types through mars-caret's socket first (wtype is only its fallback), which
# commits into whatever field has your focus: pointed nowhere here, so it falls to the
# (kept) wtype. The rest of mars-caret's socket users are mars-dictate's, not the host's.
from mars_shell.panels.emoji import panel as emoji_panel
emoji_panel.CARET_SOCK = RUNTIME / "mars-caret-kept-from-dev.sock"
host.APP_ID = f"dev.marsian.shell.{DEV}"
host.SOCKET = SOCK
host.PIDFILE = RUNTIME / f"mars-shell-{DEV}.pid"
host.MARKS = RUNTIME / f"mars-shell-{DEV}"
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
# Every layer stays on the dev output, whatever a panel asks for: one that opens where your
# pointer is (the emoji panel, asked for a reaction) would otherwise open on your screen.
_set_monitor = LayerShell.set_monitor
def dev_monitor(win, _monitor):
    from gi.repository import Gdk
    monitors = Gdk.Display.get_default().get_monitors()
    for i in range(monitors.get_n_items()):
        if monitors.get_item(i).get_connector() == OUTPUT:
            return _set_monitor(win, monitors.get_item(i))
    print(f"dev host: no {OUTPUT} for a layer", flush=True)
LayerShell.set_monitor = dev_monitor
# ...and from the moment it's a layer, including one made through a layer_window imported
# before the wrapper above (shared/frost.py's: a frosted sheet's frost, which asks for no
# monitor, went to your focused screen and dimmed it)
_init_for_window = LayerShell.init_for_window
def dev_init(win):
    _init_for_window(win)
    dev_monitor(win, None)
LayerShell.init_for_window = dev_init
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
# Your real accounts are only ever read from here: a test opening one of your chats must
# never mark it read, say you're online or typing, play, react, send or change anything.
# Only the stand-in daemon (fake_inbox.py: "Demo") is free to be acted on.
from mars_shell.panels.inbox import client as inbox_client
inbox_client.SHOW_DEMO = True  # (the real shell leaves it out)
READ_ONLY = {"ListChats", "ListArchived", "Members", "GetChat", "ListMessages", "LinkPreview", "Search",
             "Starred", "Pins", "MessageInfo", "ChatInfo", "Media", "Stream",
             "Topics", "ViewingTopic", "Folders", "ListFolder", "MutedStatuses"}  # (ViewingTopic: fetches a topic's page; reads only)
_call = inbox_client.Service.call
def quiet_call(self, method, *args, **kw):
    if self.name != "Demo" and method not in READ_ONLY:
        print(f"dev host: kept {self.name}.{method} from your real account", flush=True)
        failed = kw.get("failed") or (args[3] if len(args) > 3 else None)
        if failed is not None:  # (what waits on it hears so, rather than waiting on)
            failed("read-only in the dev host")
        return
    return _call(self, method, *args, **kw)
inbox_client.Service.call = quiet_call
# nor added or removed: those enable or disable your real mars-inbox@ unit (Gio.Subprocess,
# which GuardedPopen doesn't see)
from mars_shell.panels.inbox import accounts as inbox_accounts
def kept_unit(what):
    def kept(service_id, then=None):
        print(f"dev host: kept {what} of mars-inbox@{service_id} from your session", flush=True)
        if then is not None:
            then(False)
    return kept
inbox_accounts.add, inbox_accounts.remove = kept_unit("adding"), kept_unit("removing")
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
