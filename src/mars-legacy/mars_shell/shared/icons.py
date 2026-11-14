"""Theme icons drawn into a snapshot in a given color (a symbolic icon recolored), for
widgets that paint their own contents (the OSD's pill, the dictation pill)."""

from gi.repository import Gdk, Graphene, Gtk


class SymbolicIcons:
    """Looks each icon up once (per size and scale) and draws it in any color."""

    def __init__(self, widget: Gtk.Widget):
        self.widget = widget
        self.cache = {}  # (name, size, scale) -> paintable

    def clear(self) -> None:
        self.cache.clear()

    def draw(self, snapshot: Gtk.Snapshot, name: str, x: float, y: float, size: int,
             color: tuple[float, float, float], alpha: float = 1.0) -> None:
        scale = self.widget.get_scale_factor()
        paintable = self.cache.get((name, size, scale))
        if paintable is None:
            theme = Gtk.IconTheme.get_for_display(Gdk.Display.get_default())
            paintable = self.cache[(name, size, scale)] = theme.lookup_icon(
                name, None, size, scale, Gtk.TextDirection.NONE, Gtk.IconLookupFlags.FORCE_SYMBOLIC)
        fg = Gdk.RGBA()
        fg.red, fg.green, fg.blue, fg.alpha = (*color, alpha)
        snapshot.save()
        snapshot.translate(Graphene.Point().init(x, y))
        paintable.snapshot_symbolic(snapshot, size, size, [fg])
        snapshot.restore()
