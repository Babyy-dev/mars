"""Lightbox: something from a panel shown big over the frosted screen (shared.frost, as
the session menu), growing out of the place it sat in the panel and shrinking back toward
it. The panel's QR code uses it, so a phone across the table can read it.

It's the session menu's recipe: a clear layer of its own (mars-lightbox) over the frost,
and a Presence for the card; the frost starts fading as the card heads back. The one extra:
Presence grows out of a point, and there is a point (the centre of the scaling between the
two rects) from which growing by small/big takes the hero exactly from the source widget's
rect to its own. Panels are full-screen layers too, so the source's rect in its window is
the same rect in this one. Presence animates a picture rendered once, as every panel does.
The source itself is left alone (it stays put under the frost).

bright=True takes the screen's backlight to full while it's up and puts it back after,
unless it was changed in between: a few steps through logind, off the frame clock.

Click anywhere, Escape, Return or Space closes it."""

from pathlib import Path

from gi.repository import Gdk, Gio, GLib, Gtk

from .frost import Frost
from .motion import Presence
from .window import layer_window, set_monitor

GAP = 20          # px between the hero and its caption
BACKLIGHT = Path("/sys/class/backlight")
RAMP_STEPS, RAMP_MS = 8, 25   # the backlight's ease: about as long as the card's entrance


class Spot(Presence):
    """A Presence filling the window, whose origin and shrink are set (aim()) so that its
    hero starts and ends on a given rect."""

    __gtype_name__ = "MarsLightboxSpot"

    def __init__(self, child: Gtk.Widget, hero: Gtk.Widget):
        super().__init__(child)
        self.hero = hero
        self.target = None  # the source's rect, until the first frame has a layout to aim from

    def aim(self, rect) -> None:
        self.target = rect

    def do_snapshot(self, snap):
        if self.target is not None:
            ok, b = self.hero.compute_bounds(self)
            s = self.target
            r = s.size.width / b.size.width if ok and b.size.width > 0 else 0
            if 0 < r < 1:
                # the fixed point of the scaling that maps b onto s: o = (s - r*b) / (1 - r)
                self.shrink = r
                self.set_origin_px((s.origin.x - r * b.origin.x) / (1 - r),
                                   (s.origin.y - r * b.origin.y) / (1 - r))
                if self.alpha.target == 1.0 and self.alpha.value < 0.5:
                    # entering: enter() started from the old shrink before this was known
                    self.scale.value, self.scale.speed = r, 0.0
            self.target = None
        Presence.do_snapshot(self, snap)


class Backlight:
    """The screen's backlight to full and back, through logind (no root, no process per step)."""

    def __init__(self):
        devices = sorted(BACKLIGHT.iterdir()) if BACKLIGHT.is_dir() else []
        self.dev = devices[0] if devices else None
        self.before = self.last = None
        self.ramp = None
        self.bus = None

    def read(self, name: str = "brightness") -> int | None:
        try:
            return int((self.dev / name).read_text())
        except (OSError, ValueError, TypeError):
            return None

    def up(self) -> None:
        top = self.read("max_brightness")
        if self.before is None:
            self.before = self.read()
        if top is not None and self.before is not None and self.before < top:
            self.ease(self.read() or self.before, top)

    def down(self) -> None:
        """Back where it was, if it's still where this put it (nobody pressed a key)."""
        before, self.before = self.before, None
        now = self.read()
        if before is not None and now is not None and (self.last is None or abs(now - self.last) <= 1):
            self.ease(now, before)

    def ease(self, start: int, end: int) -> None:
        if self.ramp is not None:
            GLib.source_remove(self.ramp)
        steps = iter(range(1, RAMP_STEPS + 1))

        def step():
            i = next(steps, None)
            if i is None:
                self.ramp = None
                return GLib.SOURCE_REMOVE
            f = 1 - (1 - i / RAMP_STEPS) ** 2  # ease out
            self.set(round(start + (end - start) * f))
            return GLib.SOURCE_CONTINUE

        self.ramp = GLib.timeout_add(RAMP_MS, step)

    def set(self, value: int) -> None:
        self.last = value
        try:
            if self.bus is None:
                self.bus = Gio.bus_get_sync(Gio.BusType.SYSTEM)
            self.bus.call("org.freedesktop.login1", "/org/freedesktop/login1/session/auto",
                          "org.freedesktop.login1.Session", "SetBrightness",
                          GLib.Variant("(ssu)", ("backlight", self.dev.name, value)), None,
                          Gio.DBusCallFlags.NONE, 2000, None, None)
        except GLib.Error:
            pass


class Lightbox:
    """lightbox = Lightbox(panel, hero, caption); lightbox.open(source_widget); .close().
    The window carries the panel's CSS class too, so the panel's own CSS styles the hero."""

    def __init__(self, panel, hero: Gtk.Widget, caption: Gtk.Widget, *, bright: bool = True):
        self.panel = panel
        content = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=GAP,
                          halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        content.append(hero)
        content.append(caption)
        self.spot = Spot(content, hero)
        self.spot.set_hexpand(True)
        self.spot.set_vexpand(True)
        self.backlight = Backlight() if bright else None
        self.win = None
        self.frost = Frost(panel.host)
        self.closing = False

    @property
    def is_open(self) -> bool:
        return self.win is not None and self.win.get_visible() and not self.closing

    def build(self) -> None:
        win = self.win = layer_window(self.panel.host, "lightbox")
        win.add_css_class(f"mars-{self.panel.name}")
        root = Gtk.Box()  # clear: the frost is under it
        root.append(self.spot)
        win.set_child(root)
        click = Gtk.GestureClick(button=0)
        click.connect("released", lambda *_: self.close())
        root.add_controller(click)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self.on_key)
        win.add_controller(keys)

    def on_key(self, _ctrl, keyval, _code, _state) -> bool:
        if Gdk.keyval_name(keyval) in ("Escape", "Return", "KP_Enter", "space"):
            self.close()
            return True
        return False

    def open(self, source: Gtk.Widget) -> None:
        if self.win is None:
            self.build()
        native = source.get_native()
        ok, rect = source.compute_bounds(native) if native else (False, None)
        surface = native.get_surface() if native else None
        monitor = surface and Gdk.Display.get_default().get_monitor_at_surface(surface)
        connector = monitor.get_connector() if monitor else None  # the panel's output
        set_monitor(self.win, connector)
        if ok:
            self.spot.aim(rect)
        self.closing = False
        self.frost.show(self.win, connector)
        self.spot.enter()
        if self.backlight:
            self.backlight.up()

    def close(self, now: bool = False) -> None:
        if self.frost.pending is not None:  # closed before it was even over the frost
            self.frost.hide()
            if self.backlight:
                self.backlight.down()
            return
        if self.win is None or not self.win.get_visible():
            return
        if self.backlight:
            self.backlight.down()
        self.frost.hide()  # Hyprland fades it while the card heads back
        if now:
            self.closing = False
            self.spot.settle()
            self.win.set_visible(False)
            return
        if self.closing:
            return
        self.closing = True

        def gone():
            if self.closing:  # (not reopened meanwhile)
                self.closing = False
                self.win.set_visible(False)
        self.spot.leave(gone)
