"""Menu: a few choices for one thing, beside it, brought up by a right click on it (or a
long press). theme.py's `popover.menu` is its look.

    menu.attach(row, lambda: [("Pin", pin), None, ("Delete", delete, "danger")])

The choices are asked for as it opens, so they say how things stand right then ("Pin" or
"Unpin"). None is a line between groups. A choice's third part is a style class."""

from gi.repository import Gdk, Graphene, Gtk


def popup(widget: Gtk.Widget, choices: list, x: float, y: float) -> Gtk.Popover | None:
    """The menu, at (x, y) in `widget`. Gone again once a choice is made or it is left."""
    if not choices:
        return None
    pop = Gtk.Popover(css_classes=["menu"], has_arrow=False, position=Gtk.PositionType.BOTTOM)
    column = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    for choice in choices:
        if choice is None:
            column.append(Gtk.Separator())
            continue
        name, call, *style = choice
        button = Gtk.Button(label=name, css_classes=["plain", "item", *style])
        button.get_child().set_xalign(0)

        def chosen(_b, call=call):
            pop.popdown()
            call()
        button.connect("clicked", chosen)
        column.append(button)
    pop.set_child(column)
    pop.set_parent(widget)
    at = Gdk.Rectangle()
    at.x, at.y, at.width, at.height = int(x), int(y), 1, 1
    pop.set_pointing_to(at)
    # (it belongs to the widget only while it shows)
    pop.connect("closed", lambda p: p.unparent())
    pop.popup()
    return pop


def attach(widget: Gtk.Widget, choices) -> None:
    """A right click, or a long press, on `widget` brings up `choices()` beside the pointer."""
    right = Gtk.GestureClick(button=Gdk.BUTTON_SECONDARY)
    right.connect("pressed", lambda g, _n, x, y: (g.set_state(Gtk.EventSequenceState.CLAIMED),
                                                   popup(widget, choices(), x, y)))
    widget.add_controller(right)
    hold = Gtk.GestureLongPress(touch_only=True)
    hold.connect("pressed", lambda _g, x, y: popup(widget, choices(), x, y))
    widget.add_controller(hold)


def under(widget: Gtk.Widget, choices) -> None:
    """The menu below `widget` (a "more" button's)."""
    point = Graphene.Point()
    point.init(0, widget.get_height())
    popup(widget, choices(), point.x, point.y)
