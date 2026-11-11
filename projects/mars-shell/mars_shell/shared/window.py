"""Layer-shell windows, set up the same way for every panel; and app_window(), a normal one."""

from gi.repository import Gdk, Gtk
from gi.repository import Gtk4LayerShell as LayerShell

from .motion import Presence

LAYERS = {"overlay": LayerShell.Layer.OVERLAY, "top": LayerShell.Layer.TOP}
KEYBOARD = {"exclusive": LayerShell.KeyboardMode.EXCLUSIVE,
            "on-demand": LayerShell.KeyboardMode.ON_DEMAND,
            "none": LayerShell.KeyboardMode.NONE}
EDGES = {"t": LayerShell.Edge.TOP, "b": LayerShell.Edge.BOTTOM,
         "l": LayerShell.Edge.LEFT, "r": LayerShell.Edge.RIGHT}

WAYBAR_HEIGHT = 30  # panels hang just below the bar...
GAP = 8             # ...with this much air above and beside them
LIFT = -8           # px a card under the bar rises into it as it leaves (Presence's lift)
LAYER_FADE_MS = 160 # Hyprland's fade of a layer (windows.lua, layersOut): a panel that
                    # unmaps at once (animate_leave = False) has gone by then


def layer_window(app: Gtk.Application, name: str, *, layer: str = "overlay",
                 keyboard: str = "exclusive", anchors: str = "tblr") -> Gtk.ApplicationWindow:
    """A layer surface named mars-<name> (Hyprland's layer rules match on it), carrying the
    CSS class mars-<name> (the panel's scoped CSS hangs off it). anchors: any of t, b, l,
    r; all four make it cover the screen (a panel plus the click-outside area)."""
    win = Gtk.ApplicationWindow(application=app)
    win.add_css_class(f"mars-{name}")
    LayerShell.init_for_window(win)
    LayerShell.set_namespace(win, f"mars-{name}")
    LayerShell.set_layer(win, LAYERS[layer])
    LayerShell.set_keyboard_mode(win, KEYBOARD[keyboard])
    LayerShell.set_exclusive_zone(win, -1)  # margins count from the screen edge, not waybar's
    for edge in anchors:
        LayerShell.set_anchor(win, EDGES[edge], True)
    return win


def app_window(app: Gtk.Application, name: str, title: str, width: int, height: int) -> Gtk.ApplicationWindow:
    """A normal window, not a layer: for something used a while (a settings window), which
    the user moves, tiles and closes like any app's. Hyprland gives it its corners, border,
    shadow and blur (its class is the host's, dev.marsian.shell; window rules match its
    title). CSS classes mars-<name> (its scoped CSS) and .app (theme.py: an opaque ground,
    no .glass). Closing it hides it, so it reopens as it was."""
    win = Gtk.ApplicationWindow(application=app, title=title, default_width=width,
                                default_height=height, css_classes=[f"mars-{name}", "app"])
    win.set_titlebar(Gtk.Box(visible=False))  # no GTK title bar: Hyprland's tiling has none either
    return win


def on_click_outside(area: Gtk.Widget, callback) -> None:
    """Call callback() when a press lands on `area` itself, not on anything inside it: the
    transparent part of a full-screen panel, like clicking off a popover."""
    click = Gtk.GestureClick(button=0)

    def pressed(_gesture, _n, x, y):
        if area.pick(x, y, Gtk.PickFlags.DEFAULT) is area:
            callback()

    click.connect("pressed", pressed)
    area.add_controller(click)


def set_margin(win: Gtk.Window, edge: str, px: int) -> None:
    LayerShell.set_margin(win, EDGES[edge], px)


def set_keyboard(win: Gtk.Window, keyboard: str) -> None:
    """exclusive | on-demand | none, as in layer_window()."""
    LayerShell.set_keyboard_mode(win, KEYBOARD[keyboard])


def set_monitor(win: Gtk.Window, connector: str | None) -> None:
    """Put the layer on the output with this connector name (e.g. "eDP-1"); None or an
    unknown name leaves it to the compositor (the focused output)."""
    if not connector:
        return
    monitors = Gdk.Display.get_default().get_monitors()
    for i in range(monitors.get_n_items()):
        if monitors.get_item(i).get_connector() == connector:
            LayerShell.set_monitor(win, monitors.get_item(i))
            return


def popover(panel, card: Gtk.Widget, *, side: str = "end", origin=None) -> Gtk.Box:
    """The usual panel: a transparent full-screen layer (mars-<panel.name>) with `card`
    hanging under the bar at its right (side="end") or left ("start") end, growing out of
    that top corner (origin: another one, as Presence takes it), and a click anywhere
    else closing it, like a popover. Sets panel.win and panel.presence; returns the root
    (for something else on the layer)."""
    win = panel.win = layer_window(panel.host, panel.name)
    root = Gtk.Box()
    win.set_child(root)
    on_click_outside(root, panel.hide)
    end = side == "end"
    presence = panel.presence = Presence(card, origin=origin or ((1.0 if end else 0.0), 0.0), lift=LIFT)
    presence.set_hexpand(True)
    presence.set_halign(Gtk.Align.END if end else Gtk.Align.START)
    presence.set_valign(Gtk.Align.START)
    presence.set_margin_top(WAYBAR_HEIGHT + GAP)
    if end:
        presence.set_margin_end(GAP)
    else:
        presence.set_margin_start(GAP)
    root.append(presence)
    return root
