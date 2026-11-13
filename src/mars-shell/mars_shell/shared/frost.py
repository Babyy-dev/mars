"""Frost: the screen frosted (dimmed and blurred) under a sheet, on a layer of its own.

    frost = Frost(app)
    frost.show(sheet_window)   # the frost, then the sheet over it
    frost.hide()

The frost is a .scrim filling a layer (mars-frost) under the sheet's, which itself stays
clear. Why apart: GTK draws a backdrop-filter's blur again under every pixel that changes
inside it, so a card springing in on a full-screen .scrim made GTK re-blur the screen
under it every frame. Measured on the QR lightbox at 120 Hz: half its frames late, and
Hyprland's own frame rate down to ~30. Apart, the frost is drawn once and every frame of
the card is on time. So nothing that moves goes on a .scrim: a sheet sets Panel.frosted
(or, not being a panel, uses this itself) and keeps its own root clear.

Layers on the same level stack in the order they map, so the sheet is presented only
once the frost has drawn its first frame (or after FALLBACK_MS, so a sheet can't fail to
show because the frost didn't). The frost takes no pointer and no keyboard: clicks reach
the sheet, which covers the screen too. Hyprland fades its layer in and out (windows.lua).
"""

import cairo
from gi.repository import GLib, Gtk

from .window import layer_window, set_monitor

FALLBACK_MS = 100


class Frost:
    def __init__(self, app: Gtk.Application):
        self.app = app
        self.win = None
        self.pending = None  # (frame clock, handler, timeout) while a sheet waits to go over it

    def build(self) -> None:
        win = self.win = layer_window(self.app, "frost", keyboard="none")
        win.set_child(Gtk.Box(css_classes=["scrim"]))
        win.connect("realize", lambda w: w.get_surface().set_input_region(cairo.Region()))

    def show(self, sheet: Gtk.Window, connector: str | None = None) -> None:
        """The frost on the output with this connector (None: the focused one), and
        `sheet` over it."""
        if self.win is None:
            self.build()
        if self.win.get_visible() and self.pending is None:
            sheet.present()  # already up, and under it
            return
        if sheet.get_visible():
            sheet.set_visible(False)  # it has to map after the frost to be over it
        self.cancel()
        set_monitor(self.win, connector)
        self.win.present()

        def over(*_args):
            self.cancel()
            sheet.present()
            return GLib.SOURCE_REMOVE

        clock = self.win.get_frame_clock()
        handler = clock.connect("after-paint", over) if clock else None
        self.pending = (clock, handler, GLib.timeout_add(FALLBACK_MS, over))

    def hide(self) -> None:
        self.cancel()
        if self.win is not None:
            self.win.set_visible(False)  # Hyprland fades it away

    def cancel(self) -> None:
        if self.pending is None:
            return
        clock, handler, timeout = self.pending
        self.pending = None
        if handler:
            clock.disconnect(handler)
        GLib.source_remove(timeout)

    def destroy(self) -> None:
        self.cancel()
        if self.win is not None:
            self.win.destroy()
            self.win = None
