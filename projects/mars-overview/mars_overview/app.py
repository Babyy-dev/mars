"""Window and wiring: read Hyprland, capture every window, show the grid; act on picks."""

from gi.repository import Gdk, GLib, Gtk
from gi.repository import Gtk4LayerShell as LayerShell

from . import capture, hypr, theme
from .config import APP_ID, CAPTURE_WAIT_S, NAMESPACE
from .view import Overview

CSS = """
window.overview {
  background: transparent;  /* the view draws its own blurred backdrop (see view.make_backdrop) */
}
"""


class OverviewApp(Gtk.Application):
    def __init__(self):
        super().__init__(application_id=APP_ID)
        self.win = None
        self.view = None
        self.captures = None

    def do_activate(self):
        if self.win:  # launched again (key or swipe) while open: zoom back and close
            self.view.cancel()
            return
        try:
            model = hypr.load()
        except (OSError, KeyError, ValueError) as e:
            print(f"mars-overview: can't read Hyprland: {e}")
            return
        # Captures run in threads while the wallpaper decodes and GTK sets up.
        # The current workspace's windows first: its card is the only one on screen when the
        # zoom starts. The others arrive while it plays (their cards start off screen).
        current = model.workspace(model.active)
        self.captures = capture.Captures(
            current.windows if current else [],
            [w for ws in model.workspaces if ws is not current for w in ws.windows])
        wall = capture.wallpaper()
        try:
            rounding = hypr.query("getoption decoration:rounding").get("int", 0)
        except (OSError, ValueError):
            rounding = 0
        colors_css, colors = theme.load()
        textures = self.captures.collect(CAPTURE_WAIT_S)

        provider = Gtk.CssProvider()
        provider.load_from_string(colors_css + CSS)
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), provider, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)

        win = self.win = Gtk.ApplicationWindow(application=self)
        win.add_css_class("overview")
        LayerShell.init_for_window(win)
        LayerShell.set_namespace(win, NAMESPACE)
        LayerShell.set_layer(win, LayerShell.Layer.OVERLAY)
        LayerShell.set_keyboard_mode(win, LayerShell.KeyboardMode.EXCLUSIVE)
        # Exclusive zone 0: stay below the bar, so the window is exactly the work area and
        # the current workspace's card can start out covering it 1:1.
        LayerShell.set_exclusive_zone(win, 0)
        for edge in (LayerShell.Edge.TOP, LayerShell.Edge.BOTTOM, LayerShell.Edge.LEFT, LayerShell.Edge.RIGHT):
            LayerShell.set_anchor(win, edge, True)
        monitors = Gdk.Display.get_default().get_monitors()
        for i in range(monitors.get_n_items()):
            if monitors.get_item(i).get_connector() == model.monitor:
                LayerShell.set_monitor(win, monitors.get_item(i))

        self.view = Overview(model, wall, textures, colors, rounding,
                             self.on_choose, self.on_move, self.quit)
        win.set_child(self.view)
        win.present()
        self.view.grab_focus()
        self.view.open()
        if self.captures.pending:
            GLib.timeout_add(16, self.poll_captures)

    def poll_captures(self):
        self.view.add_textures(self.captures.poll())
        return bool(self.captures.pending)

    def on_choose(self, ws_id, address):
        """Switch now, while the closing zoom covers the screen: it ends on the real thing."""
        if address:
            hypr.dispatch("focuswindow", f"address:{address}")
        elif ws_id != self.view.model.active:
            hypr.dispatch("workspace", ws_id)

    def on_move(self, win, ws_id):
        hypr.dispatch("movetoworkspacesilent", f"{ws_id},address:{win.address}")
        GLib.timeout_add(120, self.reload)
        # Its new size only exists once the app redraws for it: capture it again after that.
        GLib.timeout_add(400, self.recapture, win)

    def reload(self):
        try:
            self.view.set_model(hypr.load())
        except (OSError, KeyError, ValueError):
            pass
        return False

    def recapture(self, win):
        self.captures = capture.Captures([win])
        GLib.timeout_add(16, self.poll_captures)
        return False


def main():
    return OverviewApp().run(None)
