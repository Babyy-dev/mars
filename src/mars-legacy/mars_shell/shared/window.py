"""Layer-shell windows, set up the same way for every panel; and app_window(), a normal one."""

import cairo
from gi.repository import Gdk, GLib, Gtk
from gi.repository import Gtk4LayerShell as LayerShell

from .motion import Presence

LAYERS = {"overlay": LayerShell.Layer.OVERLAY, "top": LayerShell.Layer.TOP}
KEYBOARD = {"exclusive": LayerShell.KeyboardMode.EXCLUSIVE,
            "on-demand": LayerShell.KeyboardMode.ON_DEMAND,
            "none": LayerShell.KeyboardMode.NONE}
EDGES = {"t": LayerShell.Edge.TOP, "b": LayerShell.Edge.BOTTOM,
         "l": LayerShell.Edge.LEFT, "r": LayerShell.Edge.RIGHT}

BAR_HEIGHT = 30     # panels hang just below the bar...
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
    LayerShell.set_exclusive_zone(win, -1)  # margins count from the screen edge, not the bar's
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


def on_click_outside(area: Gtk.Widget, callback, *, where: bool = False) -> None:
    """Call callback() when a press lands on `area` itself, not on anything inside it: the
    transparent part of a full-screen panel, like clicking off a popover. where=True:
    callback(x, y, button), where it landed (in area's coordinates) and with which button."""
    click = Gtk.GestureClick(button=0)

    def pressed(gesture, _n, x, y):
        if area.pick(x, y, Gtk.PickFlags.DEFAULT) is area:
            callback(x, y, gesture.get_current_button()) if where else callback()

    click.connect("pressed", pressed)
    area.add_controller(click)


def clicks_only_on(win: Gtk.Window, widgets) -> bool:
    """Let only these widgets take clicks; the rest of the window (the room around cards
    for their shadows) passes them through to whatever is under it. A layer that pops up
    over your work (toasts, the Claude pop-up) calls this whenever its cards move or
    resize. Returns SOURCE_REMOVE, so it can go straight to GLib.idle_add."""
    surface = win.get_surface()
    if surface is None:
        return GLib.SOURCE_REMOVE
    region = cairo.Region()
    for widget in widgets:
        ok, b = widget.compute_bounds(win)
        if ok and b.size.width > 0 and b.size.height > 0:
            region.union(cairo.RectangleInt(int(b.origin.x), int(b.origin.y),
                                            int(b.size.width) + 1, int(b.size.height) + 1))
    surface.set_input_region(region)
    return GLib.SOURCE_REMOVE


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
    hanging under the bar, and a click anywhere else closing it, like a popover. Each open
    it hangs centred under the bar icon that opens it (hang(), from Panel.show), growing
    out of that icon; with no such icon showing (the bar hidden, say) it hangs at the bar's
    right (side="end") or left ("start") end, growing out of that top corner (origin:
    another one, as Presence takes it). Sets panel.win and panel.presence; returns the root
    (for something else on the layer)."""
    win = panel.win = layer_window(panel.host, panel.name)
    root = Gtk.Box()
    win.set_child(root)
    on_click_outside(root, lambda x, y, button: click_off(panel, x, y, button), where=True)
    end = side == "end"
    corner = origin or ((1.0 if end else 0.0), 0.0)
    presence = panel.presence = Presence(card, origin=corner, lift=LIFT)
    presence.set_hexpand(True)
    presence.set_valign(Gtk.Align.START)
    presence.set_margin_top(BAR_HEIGHT + GAP)
    at_side(presence, end, GAP)
    root.append(presence)
    panel.hang = lambda: hang(panel, end, corner)
    return root


def click_off(panel, x: float, y: float, button: int) -> None:
    """A click off a popover() card closes it. The layer covers the bar too, so a left click
    on another bar icon also opens that icon's panel, as the bar would have: one click goes
    from panel to panel (on its own icon it only closes, as the icon toggles it)."""
    panel.hide()
    bar = panel.host.panels.get("bar")
    other = bar.panel_at(panel.win, x, y) if button == 1 and hasattr(bar, "panel_at") else None
    if other and other != panel.name:
        panel.host.dispatch(["open", other])


def at_side(presence: Gtk.Widget, end: bool, margin: int) -> None:
    """Hang it `margin` px in from the right (end) or left edge of the screen; held by that
    edge, it grows away from it as it widens."""
    presence.set_properties(halign=Gtk.Align.END if end else Gtk.Align.START,
                            margin_end=margin if end else 0, margin_start=0 if end else margin)


def hang(panel, end: bool, corner) -> None:
    """Put a popover() card centred under the bar icon that opens its panel (the bar's
    icon_span()), kept GAP in from the screen's edges, growing out of the icon. A card under
    the right half of the bar is held by its right edge, so it widens leftward, as the
    screen's right edge would make it; under the left half by its left edge. No such
    icon: back to its corner."""
    presence = panel.presence
    bar = panel.host.panels.get("bar")
    span = bar.icon_span(panel.name) if hasattr(bar, "icon_span") else None
    width = presence.child.measure(Gtk.Orientation.HORIZONTAL, -1)[1] if span else 0
    if not width:
        at_side(presence, end, GAP)
        presence.origin = corner
        return
    left, icon_width, screen, aim = span
    centre = left + icon_width / 2
    x = max(GAP, min(round(centre - width / 2), round(screen - width - GAP)))  # the card's left edge
    right_half = centre > screen / 2
    at_side(presence, right_half, round(screen - x - width) if right_half else x)
    presence.origin = (min(1.0, max(0.0, (aim - x) / width)), 0.0)
