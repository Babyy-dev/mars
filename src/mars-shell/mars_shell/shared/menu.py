"""Menu: a few choices for one thing, beside it, brought up by a right click on it (or a
long press), or by a button (under(), over()). theme.py's `popover.menu` is its look.

    menu.attach(row, lambda: [("Pin", pin), None, ("Delete", delete, "danger")])

The choices are asked for as it opens, so they say how things stand right then ("Pin" or
"Unpin"). None is a line between groups. A choice is (name, call, style...): style classes,
"current" marking the one that stands now with a tick. The name may be (glyph, name,
detail): a glyph before it and a quiet detail after it (the switcher's apps and counts). In place of call, (heading, choices)
is more to choose from: they open where these were, under that heading ("Pin…", then for
how long; "Delete…", then for whom). A choice that can't be taken back goes through one of
these, a heading asking and the choice again, never a second click on the same button.

head(close): a widget over the choices (a message's reactions), handed the way to put the
menu away; a menu can be all head. held: a widget that's marked .held while the menu is open
(a message keeps its buttons showing while the pointer is in its menu). It opens out of the
point it was asked for at and fades away once a choice is made (motion.Unfold). Arrow keys
move through it, Escape puts it away."""

from gi.repository import Gdk, GLib, Gtk

from .glyphs import GLYPH_CHECK
from .motion import Unfold
from .rows import box, label


def popup(widget: Gtk.Widget, choices: list, x: float, y: float, head=None,
          position=Gtk.PositionType.BOTTOM, held: Gtk.Widget | None = None, size=(1, 1),
          heading: str | None = None) -> Gtk.Popover | None:
    """The menu, at (x, y) in `widget` (below it, or `position`; the other side when there's
    no room); size: the box at (x, y) it keeps clear of (a point, or the whole widget). Gone
    again once a choice is made or it is left."""
    if not choices and head is None:
        return None
    pop = Unfold(css_classes=["menu"], has_arrow=False, position=position)
    column = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
    if heading:  # what the choices are for ("Delete this message?"), over them
        column.append(label(heading, "heading", "menu-heading"))
    if head is not None:
        column.append(head(pop.leave))
        if choices:
            column.append(Gtk.Separator())
    ticks = any(choice is not None and "current" in choice[2:] for choice in choices)
    for choice in choices:
        if choice is None:
            column.append(Gtk.Separator())
            continue
        name, call, *style = choice
        button = Gtk.Button(css_classes=["plain", "item", *style])
        words = box(False)
        # a name may be (glyph, name, detail): a glyph before it, a quiet detail after (a count)
        lead, name, detail = name if isinstance(name, tuple) else ("", name, "")
        if lead:
            words.append(label(lead, "glyph", "lead"))
        words.append(label(name, hexpand=True))
        if detail:
            words.append(label(detail, "detail", "num"))
        if ticks:  # (the tick's room kept on each, so what's before it lines up)
            words.append(label(GLYPH_CHECK if "current" in style else "", "check"))
        button.set_child(words)

        def chosen(_b, call=call):
            if pop.leaving:  # (chosen already: Enter again, or a key repeating)
                return
            if isinstance(call, tuple):  # (heading, choices): more, where these were
                pop.popdown()
                above, more = call
                popup(widget, more, x, y, None, position, held, size, heading=above)
            else:
                pop.leave()
                call()
        button.connect("clicked", chosen)
        column.append(button)
    pop.set_child(column)
    pop.set_parent(widget)
    at = Gdk.Rectangle()
    at.x, at.y, at.width, at.height = int(x), int(y), *(max(1, int(n)) for n in size)
    pop.set_pointing_to(at)
    if held is not None:
        held.add_css_class("held")

    def closed(p) -> None:
        if held is not None:
            held.remove_css_class("held")
        p.unparent()  # (it belongs to the widget only while it shows)
        # its choices' handlers hold it, and it holds them: a loop through GTK that Python's
        # collector can't see. Letting go of them (once the click that closed it is done)
        # frees both.
        GLib.idle_add(lambda: p.set_child(None) and False)
    pop.connect("closed", closed)
    Unfold.finish_going()  # (one still fading would keep this one from showing)
    pop.popup()
    return pop


def attach(widget: Gtk.Widget, choices, head=None, **kw) -> None:
    """A right click, or a long press, on `widget` brings up `choices()` beside the pointer
    (kw: popup()'s held, heading)."""
    right = Gtk.GestureClick(button=Gdk.BUTTON_SECONDARY)
    right.connect("pressed", lambda g, _n, x, y: (g.set_state(Gtk.EventSequenceState.CLAIMED),
                                                   popup(widget, choices(), x, y, head, **kw)))
    widget.add_controller(right)
    hold = Gtk.GestureLongPress(touch_only=True)
    hold.connect("pressed", lambda g, x, y: (g.set_state(Gtk.EventSequenceState.CLAIMED),  # (not a tap as well)
                                             popup(widget, choices(), x, y, head, **kw)))
    widget.add_controller(hold)


def under(widget: Gtk.Widget, choices, head=None, **kw) -> Gtk.Popover | None:
    """The menu below `widget` (a "more" button's), centred on it (kw: popup()'s held, heading)."""
    return popup(widget, choices(), widget.get_width() / 2, widget.get_height(), head, **kw)


def over(widget: Gtk.Widget, choices, head=None, **kw) -> Gtk.Popover | None:
    """The menu above `widget`, centred on it (what answers the thing beside it: reactions
    go over the message, not over the field under it). kw: popup()'s held, heading."""
    return popup(widget, choices(), widget.get_width() / 2, 0, head, position=Gtk.PositionType.TOP, **kw)
