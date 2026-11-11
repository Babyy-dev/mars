"""A popover() card you can pull off the bar and leave anywhere on screen.

    root = popover(self, card, ...)
    self.detach = Detach(self, root)

Until it's dragged nothing changes: it hangs under the bar, takes the keyboard, and a
click anywhere else closes it. Drag it by any part that isn't a control (buttons and
sliders keep their own presses) and it comes off: it follows the pointer, and where it's
let go it stays. Off the bar it's a thing on the desktop rather than a popover: only the
card takes the pointer (a click beside it goes to the window there), it takes the
keyboard only once clicked, and it sits on the top layer (over windows, under a
full-screen one).

While dragged it's only drawn moved (Presence.set_shift), so nothing is laid out again
as it follows the pointer; where it's let go becomes its place.

Off the bar its bottom edge stays where it was left: what opens inside it grows it
upward and collapses back down, never past the top of the screen (it's pushed down
instead). Closed, it flies home into the bar as it goes (Presence.set_home), and docks
there for the next open (dock(), from on_hide).
"""

import cairo
from gi.repository import Gdk, Gtk
from gi.repository import Gtk4LayerShell as LayerShell

from .window import GAP, LAYERS, WAYBAR_HEIGHT, set_keyboard

MOVE_PX = 8  # px a press travels before it's a drag (short of that it's still a click)
EVERYWHERE = cairo.Region(cairo.RectangleInt(0, 0, 1 << 15, 1 << 15))


class Detach:
    def __init__(self, panel, root: Gtk.Widget):
        self.panel, self.root = panel, root
        self.floating = False
        self.grab = None      # (card x, card bottom margin) as the drag began
        self.docked = None    # the presence's placement to go back to
        self.home_xy = None   # its top-left corner, docked
        self.layout_handler = None
        self.region = None    # the input region last set (a tuple, to compare)
        drag = Gtk.GestureDrag(button=Gdk.BUTTON_PRIMARY)  # on the root: it doesn't move
        drag.connect("drag-begin", self.on_begin)
        drag.connect("drag-update", self.on_update)
        drag.connect("drag-end", self.on_end)
        drag.connect("cancel", lambda *_: self.on_end())
        root.add_controller(drag)

    # ── the drag ──

    def on_begin(self, gesture, x: float, y: float) -> None:
        presence = self.panel.presence
        hit = self.root.pick(x, y, Gtk.PickFlags.DEFAULT)
        if hit is None or not (hit is presence or hit.is_ancestor(presence)):
            gesture.set_state(Gtk.EventSequenceState.DENIED)  # outside: a click-outside
            return
        self.grab = None

    def on_update(self, gesture, dx: float, dy: float) -> None:
        presence = self.panel.presence
        if self.grab is None:
            if dx * dx + dy * dy < MOVE_PX * MOVE_PX:
                return
            if not self.floating and not self.float():
                gesture.set_state(Gtk.EventSequenceState.DENIED)
                return
            gesture.set_state(Gtk.EventSequenceState.CLAIMED)  # a drag now, not a click
            self.grab = (presence.get_margin_start(), presence.get_margin_bottom())
        x, bottom = self.clamp(*self.grab, dx, dy)
        sx, sy = x - presence.get_margin_start(), presence.get_margin_bottom() - bottom
        presence.set_shift(sx, sy)  # drawn there; laid out there only once let go
        ok, b = presence.compute_bounds(self.root)
        if ok:
            self.set_region(b.origin.x + sx, b.origin.y + sy, b.size.width, b.size.height)

    def on_end(self, *_args) -> None:
        presence = self.panel.presence
        if self.grab is not None and self.floating:
            sx, sy = presence.shift
            presence.set_margin_start(round(presence.get_margin_start() + sx))
            presence.set_margin_bottom(round(presence.get_margin_bottom() - sy))
            presence.set_shift(0, 0)
            LayerShell.set_layer(self.panel.win, LAYERS["top"])
        self.grab = None

    def clamp(self, x: float, bottom: float, dx: float, dy: float) -> tuple[int, int]:
        """Its left edge and bottom margin moved by (dx, dy), kept on screen and below
        the bar."""
        presence = self.panel.presence
        width, height = self.root.get_width(), self.root.get_height()
        w, h = presence.get_width(), presence.get_height()
        x = max(GAP, min(x + dx, width - w - GAP))
        bottom = max(GAP, min(bottom - dy, height - h - WAYBAR_HEIGHT - GAP))
        return round(x), round(bottom)

    def set_region(self, x, y, w, h) -> None:
        """Only this rectangle takes the pointer."""
        region = (int(x), int(y), int(w) + 1, int(h) + 1)
        surface = self.panel.win.get_surface()
        if region != self.region and surface is not None:
            self.region = region
            surface.set_input_region(cairo.Region(cairo.RectangleInt(*region)))

    # ── off the bar and back ──

    def float(self) -> bool:
        """Off the bar, where it is now: placed by its left and bottom edges from here on."""
        presence = self.panel.presence
        ok, bounds = presence.compute_bounds(self.root)
        clock = self.panel.win.get_frame_clock()
        if not ok or clock is None:
            return False
        self.docked = (presence.get_halign(), presence.get_valign(), presence.get_margin_start(),
                       presence.get_margin_end(), presence.get_margin_top())
        x, y = bounds.origin.x, bounds.origin.y
        self.home_xy = (x, y)
        bottom = self.root.get_height() - y - bounds.size.height
        presence.set_properties(halign=Gtk.Align.START, valign=Gtk.Align.END, margin_end=0,
                                margin_top=0, margin_start=round(x), margin_bottom=round(bottom))
        set_keyboard(self.panel.win, "on-demand")
        self.region = None
        self.layout_handler = clock.connect("layout", self.on_layout)
        self.floating = True
        return True

    def dock(self) -> None:
        """Back under the bar, as popover() placed it (for the next open)."""
        if not self.floating:
            return
        self.floating = False
        self.grab = None
        clock = self.panel.win.get_frame_clock()
        if clock is not None and self.layout_handler:
            clock.disconnect(self.layout_handler)
        self.layout_handler = None
        halign, valign, start, end, top = self.docked
        presence = self.panel.presence
        presence.set_properties(halign=halign, valign=valign, margin_start=start,
                                margin_end=end, margin_top=top, margin_bottom=0)
        presence.set_shift(0, 0)
        presence.set_home(None)
        LayerShell.set_layer(self.panel.win, LAYERS["overlay"])
        set_keyboard(self.panel.win, "exclusive")
        if surface := self.panel.win.get_surface():
            surface.set_input_region(EVERYWHERE)
        self.region = None

    def on_layout(self, _clock) -> None:
        """Each laid-out frame while off the bar: grown past the top of the screen, it's
        pushed down; only the card takes the pointer; and its way home is from here."""
        presence = self.panel.presence
        ok, b = presence.compute_bounds(self.root)
        if not ok or self.grab is not None:  # (a drag keeps its region itself)
            return
        if b.origin.y < WAYBAR_HEIGHT + GAP:
            presence.set_margin_bottom(max(GAP, round(presence.get_margin_bottom()
                                                      - (WAYBAR_HEIGHT + GAP - b.origin.y))))
        self.set_region(b.origin.x, b.origin.y, b.size.width, b.size.height)
        presence.set_home((self.home_xy[0] - b.origin.x, self.home_xy[1] - b.origin.y))
