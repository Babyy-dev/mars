"""A map of a place, for a location sent without a picture of one (ours, or one whose message
wasn't kept whole): OpenStreetMap's tiles around it, a pin on it.

Drawn the way a phone draws a shared place: once, from the map service, then kept. A card's
tiles are asked for only once it is scrolled into sight (not for every place in a chat's
history), fetched and decoded off the main loop, kept on disk (a place costs the network
once, ever) and the last few in memory, and drawn into a box already its final size, so
nothing moves when they come. Zoom 16 tiles at half size: sharp on a scaled screen.

OpenStreetMap's tile policy: say what is asking (AGENT), keep what came, never ask twice at
once, back off when told to (STALL_S after a 403 or 429), and credit it on the map."""

import math
import os
import queue
import threading
import urllib.error
import urllib.request
from collections import OrderedDict
from pathlib import Path

from gi.repository import Gdk, GLib, Graphene, Gtk

from mars_shell.shared.rows import label

ZOOM = 16
DRAWN = 128      # px a tile is drawn at (zoom 16 at half: a street's zoom, sharp at 2x)
SERVER = "https://tile.openstreetmap.org/{z}/{x}/{y}.png"
AGENT = "mars-inbox/1.0 (personal desktop messaging client)"
CACHE = Path(os.environ.get("XDG_CACHE_HOME") or Path.home() / ".cache") / "mars" / "maps"
NOT_AFTER_S = 8  # a tile that hasn't come by then: the map stays as it is
STALL_S = 600    # told to slow down (403, 429): no asking for this long
KEPT = 96        # tiles kept in memory (~256 KB each), the latest used

_textures: "OrderedDict[tuple, Gdk.Texture]" = OrderedDict()  # (z, x, y) -> its picture, latest used last
_waiting: dict[tuple, list] = {}  # (z, x, y) being fetched -> the maps that want it
_failed: dict[tuple, float] = {}  # (z, x, y) that didn't come -> when (not asked again for RETRY_S)
RETRY_S = 60
_asks: queue.Queue = queue.Queue()
_stalled_until = 0.0


def tile_of(latitude: float, longitude: float, zoom: int = ZOOM) -> tuple[float, float]:
    """Where a place is in tiles at `zoom` (Web Mercator): (x, y), fractional."""
    n = 2 ** zoom
    lat = math.radians(max(-85.0511, min(85.0511, latitude)))
    x = (longitude + 180.0) / 360.0 * n
    y = (1.0 - math.asinh(math.tan(lat)) / math.pi) / 2.0 * n
    return x, y


def _work() -> None:
    """A fetcher (two, daemon threads: quitting never waits for one)."""
    while True:
        key = _asks.get()
        texture = _fetch(*key)
        GLib.idle_add(_came, key, texture)


def _fetch(z: int, x: int, y: int) -> Gdk.Texture | None:
    """The tile's picture, from the disk or else the server, decoded here (off the main loop)."""
    path = CACHE / str(z) / str(x) / f"{y}.png"
    if not path.exists() and not _download(z, x, y, path):
        return None
    try:
        return Gdk.Texture.new_from_filename(str(path))
    except GLib.Error:
        path.unlink(missing_ok=True)  # (a broken file isn't kept: asked again next time)
        return None


def _download(z: int, x: int, y: int, path: Path) -> bool:
    global _stalled_until
    if GLib.get_monotonic_time() / 1e6 < _stalled_until:
        return False
    try:
        request = urllib.request.Request(SERVER.format(z=z, x=x, y=y), headers={"User-Agent": AGENT})
        with urllib.request.urlopen(request, timeout=NOT_AFTER_S) as answer:
            data = answer.read()
        path.parent.mkdir(parents=True, exist_ok=True)
        part = path.with_name(f"{path.name}.{threading.get_ident()}.part")
        part.write_bytes(data)
        part.replace(path)  # (whole or not at all: never half a tile kept)
        return True
    except urllib.error.HTTPError as e:
        if e.code in (403, 429):
            _stalled_until = GLib.get_monotonic_time() / 1e6 + STALL_S
        return False
    except Exception:  # (offline, a cut-off answer, a full disk: no map this time)
        return False


for _n in range(2):
    threading.Thread(target=_work, name="inbox-map", daemon=True).start()


def _came(key: tuple, texture: Gdk.Texture | None) -> bool:
    if texture is None:
        _failed[key] = GLib.get_monotonic_time() / 1e6
    else:
        _failed.pop(key, None)
        _textures[key] = texture
        while len(_textures) > KEPT:
            _textures.popitem(last=False)
    for widget in _waiting.pop(key, ()):
        widget.queue_draw()
    return False


class Map(Gtk.Widget):
    """The map around (latitude, longitude), width x height, the place in the middle."""

    __gtype_name__ = "MarsInboxMap"

    def __init__(self, latitude: float, longitude: float, width: int, height: int, **kw):
        super().__init__(css_classes=["map"], overflow=Gtk.Overflow.HIDDEN, **kw)
        self.size = (width, height)
        self.centre = tile_of(latitude, longitude)
        self.asked = False
        # (the adjustment of the scrolled view it's in, the handlers' ids) till it's asked: they
        # hold it, so they go when it does (unmap, which always comes before it is let go)
        self.watching = None
        self.connect("map", Map._shown)  # (functions, not closures over it: see motion.press)
        self.connect("unmap", Map._hidden)
        pin = label("\U000F034E", "glyph", "pin", halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        credit = label("© OpenStreetMap contributors", "credit", halign=Gtk.Align.END, valign=Gtk.Align.END)
        for part in (pin, credit):
            part.set_parent(self)
        self.parts = [pin, credit]

    def do_dispose(self):
        Map._hidden(self)
        for part in self.parts:
            part.unparent()
        self.parts = []

    def do_measure(self, orientation, _for_size):
        n = self.size[0] if orientation == Gtk.Orientation.HORIZONTAL else self.size[1]
        return n, n, -1, -1

    def do_size_allocate(self, width, height, baseline):
        for part in self.parts:
            part.allocate(width, height, baseline, None)
        if not self.asked and self.get_mapped():  # (laid out now: where it is can be told)
            GLib.idle_add(Map._look, self)

    def tiles(self) -> list[tuple[int, int, float, float]]:
        """The tiles it shows: (x, y, where its corner goes), around the middle of where it is."""
        w, h = self.get_width() or self.size[0], self.get_height() or self.size[1]
        cx, cy = self.centre
        left, top = cx - w / 2 / DRAWN, cy - h / 2 / DRAWN
        n = 2 ** ZOOM
        out = []
        for tx in range(math.floor(left), math.floor(cx + w / 2 / DRAWN) + 1):
            for ty in range(math.floor(top), math.floor(cy + h / 2 / DRAWN) + 1):
                if 0 <= ty < n:
                    out.append((tx % n, ty, (tx - left) * DRAWN, (ty - top) * DRAWN))
        return out

    def in_sight(self) -> bool:
        """Some of it within the scrolled view it's in (or no scrolled view: it shows)."""
        view = self.get_ancestor(Gtk.ScrolledWindow)
        if view is None:
            return True
        ok, b = self.compute_bounds(view)
        return ok and b.size.height > 0 and b.origin.y < view.get_height() and b.origin.y + b.size.height > 0

    @staticmethod
    def _shown(widget) -> None:
        """On screen (in the page, maybe out of sight): its tiles once it's scrolled into sight."""
        if widget.asked or widget.watching is not None:
            return
        view = widget.get_ancestor(Gtk.ScrolledWindow)
        if view is not None:
            adjustment = view.get_vadjustment()
            ids = [adjustment.connect(name, Map._scrolled, widget) for name in ("value-changed", "changed")]
            widget.watching = (adjustment, ids)
        GLib.idle_add(Map._look, widget)  # (where it is once laid out)

    @staticmethod
    def _hidden(widget) -> None:
        if widget.watching is not None:
            adjustment, ids = widget.watching
            for handler in ids:
                adjustment.disconnect(handler)
            widget.watching = None

    @staticmethod
    def _scrolled(_adjustment, widget) -> None:
        Map._look(widget)

    @staticmethod
    def _look(widget) -> bool:
        if not widget.asked and widget.get_mapped() and widget.in_sight():
            Map._hidden(widget)
            widget.ask()
        return False

    def ask(self) -> None:
        """Its tiles, any not in memory (fetched, or read again from disk: let go of since)."""
        self.asked = True
        now = GLib.get_monotonic_time() / 1e6
        for tx, ty, _x, _y in self.tiles():
            key = (ZOOM, tx, ty)
            if key in _textures or now - _failed.get(key, -RETRY_S) < RETRY_S:
                continue
            if key in _waiting:  # (asked already, by another map: told too when it comes)
                _waiting[key].append(self)
            else:
                _waiting[key] = [self]
                _asks.put(key)

    def do_snapshot(self, snap) -> None:
        if not self.asked:  # (drawn: laid out by now, so where it is can be told)
            GLib.idle_add(Map._look, self)
        missing = False
        for tx, ty, x, y in self.tiles():
            texture = _textures.get((ZOOM, tx, ty))
            missing |= texture is None and (ZOOM, tx, ty) not in _waiting
            if texture is not None:
                _textures.move_to_end((ZOOM, tx, ty))
                snap.append_texture(texture, Graphene.Rect().init(x, y, DRAWN, DRAWN))
        for part in self.parts:
            self.snapshot_child(part, snap)
        if self.asked and missing:  # (let go of from memory since, or failed a while ago: again)
            GLib.idle_add(Map._again, self)

    @staticmethod
    def _again(widget) -> bool:
        if widget.get_mapped():
            widget.ask()
        return False
