"""Window and wiring. The app runs in the background, hidden, between overviews (started at
login, or by the first swipe), so opening one is only capturing and drawing: no Python or
GTK start-up. The launcher toggles it with SIGUSR1.

Memory: GTK's GPU renderer keeps what one overview used (~100MB) for as long as the process
lives, so a little while after closing, the app re-executes itself: same pid, back to its
starting ~21MB. Nothing an overview needs (wallpaper, pictures, PIL) is kept in between.
"""

import os
import signal
import sys
import threading

from gi.module import get_introspection_module
from gi.repository import Gdk, GLib, Gtk
from gi.repository import Gtk4LayerShell as LayerShell

from . import capture, gpu, hypr, theme, touch
from .config import (APP_ID, CAPTURE_WAIT_S, CLOSE_AT, FLICK_MM_S, LIVE_FPS, LIVE_OTHERS, LIVE_OTHERS_FPS, NAMESPACE,
                     OPEN_AT, RESPAWN_S, SHOT_MM, TRAVEL_MM)
from .view import Overview

PIDFILE = os.environ.get("XDG_RUNTIME_DIR", "/tmp") + "/mars-overview.pid"
TOUCHPAD_OFF = os.environ.get("XDG_RUNTIME_DIR", "/tmp") + "/mars-touchpad-off"
CSS = """
window.overview {
  background: transparent;  /* the view draws its own blurred backdrop (see view.make_backdrop) */
}
"""


class Jobs:
    """Calls run on up to `threads` threads, starting now; results() waits for them. Threads
    only live while there's work: unlike a concurrent.futures pool, whose import alone costs
    the waiting app ~1MB."""

    def __init__(self, calls, threads=8):
        self.out = [None] * len(calls)
        self.todo = iter(enumerate(calls))
        self.left = len(calls)
        self.lock = threading.Lock()
        self.done = threading.Event()
        if not calls:
            self.done.set()
        for _ in range(min(threads, len(calls))):
            threading.Thread(target=self.work, daemon=True).start()

    def work(self):
        while True:
            with self.lock:
                i, call = next(self.todo, (None, None))
            if call is None:
                return
            try:
                result = call()
            except Exception as e:  # noqa: BLE001 (a worker mustn't die silently)
                print(f"mars-overview: {e!r}", file=sys.stderr)
                result = None
            with self.lock:
                self.out[i] = result
                self.left -= 1
                if not self.left:
                    self.done.set()

    def results(self, timeout):
        """Each call's result; None for any that failed or hasn't finished within `timeout` s."""
        self.done.wait(timeout)
        with self.lock:
            return list(self.out)


class OverviewApp(Gtk.Application):
    def __init__(self, open_now=True):
        super().__init__(application_id=APP_ID)
        self.open_now = open_now  # False with --daemon: start hidden, wait for the first swipe
        self.win = None
        self.view = None
        self.live = None
        self.gpu = None
        self.gpu_others = None  # other workspaces' windows (LIVE_OTHERS)
        self.pulse = None       # makes Hyprland fill the captures (gpu.Pulse)
        self.gpu_served = set()  # windows the GPU helper has delivered frames for
        self.gpu_lost = set()    # windows it can't do (grim keeps those fresh instead)
        self.provider = None
        self.respawn_timer = 0
        self.swipe = None  # what the four fingers on the touchpad are doing: open/close/shot

    def do_startup(self):
        Gtk.Application.do_startup(self)
        self.hold()  # keep running with no window shown
        self.provider = Gtk.CssProvider()
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), self.provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)

        win = self.win = Gtk.ApplicationWindow(application=self)
        win.add_css_class("overview")
        LayerShell.init_for_window(win)
        LayerShell.set_namespace(win, NAMESPACE)
        LayerShell.set_layer(win, LayerShell.Layer.OVERLAY)
        LayerShell.set_keyboard_mode(win, LayerShell.KeyboardMode.EXCLUSIVE)
        # The whole screen, bar included: on a workspace with a fullscreen window the top
        # strip is that window, which would otherwise stay there, sharp, above the grid.
        LayerShell.set_exclusive_zone(win, -1)
        for edge in (LayerShell.Edge.TOP, LayerShell.Edge.BOTTOM, LayerShell.Edge.LEFT, LayerShell.Edge.RIGHT):
            LayerShell.set_anchor(win, edge, True)

        GLib.unix_signal_add(GLib.PRIORITY_HIGH, signal.SIGUSR1, self.on_signal)
        for sig in (signal.SIGTERM, signal.SIGINT):  # quit properly: the pidfile goes too
            GLib.unix_signal_add(GLib.PRIORITY_HIGH, sig, lambda: (self.quit(), False)[1])
        # A respawn blocks USR1 across exec, so a swipe in between waits instead of killing
        # us; it arrives now that the handler exists.
        signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGUSR1})
        with open(PIDFILE, "w") as f:
            f.write(f"{os.getpid()}\n")
        touch.Swipes(self.swipe_begin, self.swipe_update, self.swipe_end).start()
        capture.drop_orphans()
        self.connect("shutdown", lambda *_: self.forget_pid())

    def forget_pid(self):
        try:
            with open(PIDFILE) as f:
                mine = f.read().strip() == str(os.getpid())
            if mine:
                os.unlink(PIDFILE)
        except OSError:
            pass

    def do_activate(self):
        # Our own start (unless --daemon), or another launch that found no pidfile.
        if self.open_now:
            self.toggle()
        self.open_now = True

    def on_signal(self):
        self.toggle()
        return True

    def toggle(self):
        if self.view:
            self.view.cancel()  # zoom back, then hide
        else:
            self.show_overview()

    # ---- four-finger swipes -------------------------------------------------

    def swipe_begin(self, dy):
        if os.path.exists(TOUCHPAD_OFF):  # turned off with Fn+F5 (mars-toggle-touchpad)
            self.swipe = None
        elif self.view is None:
            if dy > 0:  # up: the overview, following the fingers
                self.swipe = "open"
                self.show_overview(tracking=True)
                if not self.view:
                    self.swipe = None
            else:       # down: a screenshot of the whole screen, once they're done
                self.swipe = "shot"
        elif dy < 0 and self.view.interactive():  # down while it's open: close it, following
            self.swipe = "close"
        else:
            self.swipe = None
        return False

    def swipe_update(self, dy):
        if self.view and self.swipe == "open":
            self.view.track(dy / TRAVEL_MM)
        elif self.view and self.swipe == "close":
            self.view.track(1 + dy / TRAVEL_MM)
        return False

    def swipe_end(self, dy, vy):
        kind, self.swipe = self.swipe, None
        v = self.view
        if kind == "shot":
            if dy <= -SHOT_MM:
                # posix_spawn, not subprocess: no respawn follows to drop that import again
                try:
                    pid = os.posix_spawnp("mars-screenshot", ["mars-screenshot", "screen"], capture.CHILD_ENV,
                                          setsid=True, file_actions=[(os.POSIX_SPAWN_OPEN, 0, os.devnull, os.O_RDONLY, 0)])
                    GLib.child_watch_add(GLib.PRIORITY_DEFAULT, pid, lambda *_: None)  # GLib reaps it
                except OSError as e:
                    print(f"mars-overview: can't take the screenshot: {e}", file=sys.stderr)
        elif kind == "open" and v:
            if vy > FLICK_MM_S or (v.p >= OPEN_AT and vy > -FLICK_MM_S):
                v.settle(opened_before=False)
            else:
                v.cancel(released=True)
        elif kind == "close" and v:
            if vy < -FLICK_MM_S or (v.p <= CLOSE_AT and vy < FLICK_MM_S):
                v.cancel(released=True)
            else:
                v.settle(opened_before=True)
        return False

    # ---- open -------------------------------------------------------------

    def show_overview(self, tracking=False):
        if self.respawn_timer:
            GLib.source_remove(self.respawn_timer)
            self.respawn_timer = 0
        try:
            model = hypr.load()
        except (OSError, KeyError, ValueError) as e:
            print(f"mars-overview: can't read Hyprland: {e}", file=sys.stderr)
            return
        current = model.workspace(model.active)
        windows = [(ws, w) for ws in model.workspaces for w in ws.windows if w.stable_id]
        capture.prune_thumbs({w.stable_id for _, w in windows})
        # Only the screen is captured before showing (~35ms): the zoom starts on it. Meanwhile
        # the other cards get last time's pictures. The current card goes live as soon as it
        # shows (start_gpu); grim's fresh pictures follow once the zoom is done (start_live).
        others = [w for ws, w in windows if ws is not current]
        jobs = Jobs([lambda: capture.grab(["-o", model.monitor]), capture.wallpaper,
                     *[lambda sid=w.stable_id: capture.load_thumb(sid) for w in others]])
        # meanwhile, on this thread:
        try:
            rounding = hypr.query("getoption decoration:rounding").get("int", 0)
        except (OSError, ValueError):
            rounding = 0
        colors_css, colors = theme.load()
        self.provider.load_from_string(colors_css + CSS)
        raw_shot, wall, *thumbs = jobs.results(CAPTURE_WAIT_S)
        shot = capture.texture(raw_shot)
        textures = {w.address: capture.texture(raw) for w, raw in zip(others, thumbs)}

        monitors = Gdk.Display.get_default().get_monitors()
        for i in range(monitors.get_n_items()):
            if monitors.get_item(i).get_connector() == model.monitor:
                LayerShell.set_monitor(self.win, monitors.get_item(i))

        self.view = Overview(model, wall, shot, {a: t for a, t in textures.items() if t}, colors, rounding,
                             self.on_choose, self.on_move, self.on_closed, on_opened=self.start_live)
        self.pulse = gpu.Pulse(self.flush_live)
        stack = Gtk.Overlay(child=self.view)
        stack.add_overlay(self.pulse)
        self.win.set_child(stack)
        self.win.present()
        self.view.grab_focus()
        self.start_gpu()
        if not tracking:  # a swipe moves it itself
            self.view.open()

    def live_jobs(self, model):
        # Other workspaces' windows are only ever small. The current one's are full size
        # (closing zooms back into them), unless the GPU helper shows those: then grim's
        # picture is only the thumbnail for next time.
        half = model.px_width // 2
        full = 0 if not self.gpu else half
        return [(w.address, w.stable_id, full if ws.id == model.active else half)
                for ws in model.workspaces for w in ws.windows if w.stable_id]

    def current_windows(self, model):
        current = model.workspace(model.active)
        return [(w.address, w.stable_id) for w in (current.windows if current else []) if w.stable_id]

    def start_gpu(self):
        """The current workspace's windows live through the GPU helper from the moment the
        overview shows, so they already play while the fingers drag it open (as they do
        while dragging it closed). It's cheap (~0.5% of a core); grim waits for start_live."""
        self.gpu_served = set()
        self.gpu_lost = set()
        mine = self.current_windows(self.view.model)
        if mine and gpu.GpuLive.available():
            self.gpu = gpu.GpuLive(mine, self.deliver_texture, self.gpu_gone, LIVE_FPS, LIVE_FPS)
            self.pulse.start(LIVE_FPS)

    def start_live(self):
        """The zoom is done: from now on keep the cards' pictures fresh with grim: every
        window once, and again and again the current workspace's windows the GPU helper
        can't show (all of them, without it). Grim waits until now because captures slow
        each other down and would make the zoom stutter."""
        if not self.view:
            return
        model = self.view.model
        mine = {a for a, _ in self.current_windows(model)}
        self.live = capture.Live(self.deliver, model.px_width // 2)
        jobs = self.live_jobs(model)
        if self.gpu_lost:  # gone before grim started: full size, like gpu_gone does
            jobs = [(a, sid, 0 if a in self.gpu_lost else w) for a, sid, w in jobs]
        self.live.set_jobs(jobs, loop=(mine & self.gpu_lost) if self.gpu else mine)
        self.live.start()
        others = [(w.address, w.stable_id) for ws in model.workspaces if ws.id != model.active
                  for w in ws.windows if w.stable_id]
        if LIVE_OTHERS and others and gpu.GpuLive.available():
            # one that can't be captured this way keeps grim's picture from the pass above
            # on the current card's clock if it has one, else on its own
            tick = LIVE_FPS if self.gpu else LIVE_OTHERS_FPS
            self.gpu_others = gpu.GpuLive(others, self.deliver_texture, lambda _a: None, LIVE_OTHERS_FPS, tick)
            self.pulse.start(tick)

    def flush_live(self):
        for g in (self.gpu, self.gpu_others):
            if g:
                g.flush()

    def deliver(self, address, raw):
        # grim's picture of a window the GPU helper already shows live would be older
        if self.view and address not in self.gpu_served:
            self.view.add_textures({address: capture.texture(raw)}, live=True)
        return False

    def deliver_texture(self, address, texture):
        if self.view:
            self.gpu_served.add(address)
            self.view.add_textures({address: texture}, live=True)

    def gpu_gone(self, address):
        """The helper can't do this window: grim keeps it fresh instead."""
        self.gpu_served.discard(address)
        self.gpu_lost.add(address)
        if self.live:  # full size again: it's the current card, not just a thumbnail
            self.live.set_jobs([(a, sid, 0 if a == address else w) for a, sid, w in self.live.jobs])
            self.live.loop.add(address)

    # ---- close ------------------------------------------------------------

    def on_closed(self):
        # From idle: hiding inside a frame (where the zoom ends) upsets GTK's frame clock.
        GLib.idle_add(self.hide_overview)

    def hide_overview(self):
        if self.live:
            self.live.stop.set()
            self.live = None
        for g in (self.gpu, self.gpu_others):
            if g:
                g.stop()
        self.gpu = self.gpu_others = None
        if self.pulse:
            self.pulse.stop()
            self.pulse = None
        self.win.set_visible(False)
        self.win.set_child(None)
        if self.view:
            self.view.release()
        self.view = None
        self.respawn_timer = GLib.timeout_add(int(RESPAWN_S * 1000), self.respawn)
        return False

    def respawn(self):
        """Start over as a fresh process (same pid, so the launcher still finds us)."""
        self.respawn_timer = 0
        if self.view:
            return False
        signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGUSR1})
        args = [sys.executable, "-S", "-m", "mars_overview", "--daemon"]  # -S: see __main__
        try:
            os.execv(sys.executable, args)
        except OSError as e:  # stay as we are
            signal.pthread_sigmask(signal.SIG_UNBLOCK, {signal.SIGUSR1})
            print(f"mars-overview: respawn failed: {e}", file=sys.stderr)
        return False

    # ---- actions ----------------------------------------------------------

    def on_choose(self, ws_id, address):
        """Switch now, while the closing zoom covers the screen: it ends on the real thing."""
        if address:
            hypr.dispatch(f"hl.dsp.focus({{ window = 'address:{address}' }})")
        elif ws_id != self.view.model.active:
            hypr.dispatch(f"hl.dsp.focus({{ workspace = '{ws_id}' }})")

    def on_move(self, win, ws_id):
        hypr.dispatch(f"hl.dsp.window.move({{ window = 'address:{win.address}', workspace = '{ws_id}', follow = false }})")
        GLib.timeout_add(120, self.reload)  # the live captures pick up its new size

    def reload(self):
        if self.view:
            try:
                model = hypr.load()
            except (OSError, KeyError, ValueError):
                return False
            self.view.set_model(model)
            if self.live:
                self.live.set_jobs(self.live_jobs(model))
        return False


def main():
    app = OverviewApp(open_now="--daemon" not in sys.argv)
    # A --daemon start that raced the first one past the launcher's pidfile check (login +
    # SUPER+SHIFT+R in the same second) would forward "activate", which opens the overview.
    if not app.open_now and app.register(None) and app.get_is_remote():
        os._exit(0)  # skip GApplication teardown and its "did not unregister" warning
    # GApplication's own run, not PyGObject's wrapper of it, which loads asyncio (see
    # __main__) to let Python signal handlers run; do_startup handles its signals in GLib.
    return get_introspection_module("Gio").Application.run(app, None)
