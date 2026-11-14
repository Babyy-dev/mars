"""mars-clipboard: searchable, scrollable clipboard history (cliphist backend).
It lives in mars-shell (src/mars-legacy), which imports this file and runs
ClipboardPanel; `mars-clipboard` asks it to toggle (SUPER+V calls mars-shell directly).

  type        filter (all words must match; try "image", "video", "color")
  ↑ ↓ / Tab   move            Enter        paste into the focused window
  Ctrl+J/K    move            Shift+Enter  copy only
  PgUp/PgDn   jump            Delete       remove entry (when search cursor is at end)
  Esc, or a click outside it: close

SUPER+V again while it's open closes it, so one key toggles it.
The history is read fresh on every open (off the main thread: the first frame never
waits for cliphist), its rows are built a chunk per idle so the first rows show at once,
and it's all dropped on close. Thumbnails are made once and kept on disk (an entry's
content never changes), so a reopen shows them straight from the cache.
Copied files (e.g. screen recordings) are re-copied as files (text/uri-list),
images with their image type, so pasting gives the same thing as the original.
Colors come from ~/.config/mars/theme/colors.css (mars-theme).
"""

import hashlib
import os
import re
import subprocess
import threading
from dataclasses import dataclass, field
from itertools import islice
from pathlib import Path
from urllib.parse import unquote, urlparse

import gi


gi.require_version("GdkPixbuf", "2.0")
gi.require_version("Pango", "1.0")
from gi.repository import Gdk, GdkPixbuf, GLib, Gtk, Pango

from mars_shell.shared import hypr
from mars_shell.shared.elastic import elastic
from mars_shell.shared.motion import Glide, Presence
from mars_shell.shared.tokens import PILL, SHADOW_ROOM, SMALL
from mars_shell.shared.window import click_off, layer_window, on_click_outside
from mars_shell.panel import Panel

CHILD_ENV = {k: v for k, v in os.environ.items() if k != "LD_PRELOAD"}
WIDTH = 800 + 2 * SHADOW_ROOM[0]  # an 800px box, same as the launcher, and its shadow's room (CSS margins)
LIST_HEIGHT = 339  # fixed: the box is 465px tall (126px of it is search/footer)
THUMB_W, THUMB_H = 320, 140
PASTE_DELAY_MS = 120  # let focus return to the previous window before Ctrl+V
FIRST_ROWS = 25       # built before the first frame (the list shows ~6); the rest come an idle at a time
ROW_CHUNK = 50        # rows per idle: a frame waits for at most this many
CACHE = Path(os.environ.get("XDG_CACHE_HOME") or "~/.cache").expanduser() / "mars" / "clipthumbs"
CACHE_KEEP = 200      # thumbnails kept on disk (the least recently shown go first)

# "[[ binary data 34 KiB png 1200x800 ]]"
BINARY = re.compile(r"^\[\[ binary data (?P<size>.+?) (?P<fmt>\w+) (?P<w>\d+)x(?P<h>\d+) \]\]$")
COLOR = re.compile(r"^\s*(#[0-9a-fA-F]{3}|#[0-9a-fA-F]{6}|#[0-9a-fA-F]{8}|rgba?\([\d\s.,%]+\))\s*$")
FILE_KINDS = {
    "video": ({"mp4", "mkv", "webm", "mov", "avi"}, "󰕧"),
    "image": ({"png", "jpg", "jpeg", "gif", "webp", "bmp", "svg"}, "󰋩"),
    "audio": ({"mp3", "flac", "ogg", "opus", "wav", "m4a"}, "󰎆"),
    "pdf": ({"pdf"}, "󰈦"),
}
ICON_TEXT, ICON_FILE, ICON_FOLDER, ICON_IMAGE = "󰅍", "󰈔", "󰉋", "󰋩"

# One horizontal inset (16px) for the search icon, row icons and the key hints, and
# equal vertical rhythm top and bottom, so everything lines up in one column.
CSS = f"""
.main   {{ margin: {SHADOW_ROOM[1]}px {SHADOW_ROOM[0]}px {SHADOW_ROOM[2]}px; }}  /* a shared .glass.padded; rows nest in its corners; the margin is the shadow's room */
.thumb  {{ border-radius: {SMALL}px; margin-top: 6px; }}
.swatch {{ min-width: 16px; min-height: 16px; margin: 0 3px; border-radius: {PILL}px; }}

.hint   {{ min-height: 22px; padding: 0 16px; }}  /* its labels are shared .captions */
"""

KEY_HINTS = "↵ paste   ⇧↵ copy   del remove   esc close"


@dataclass
class Item:
    line: str            # raw `cliphist list` line, needed for `cliphist delete`
    id: str
    preview: str
    kind: str            # text | image | files | color
    image: dict | None = None
    files: list[Path] | None = None
    # both settled here, once, off the main thread: file kinds ask the disk, and the
    # haystack is what every keystroke searches
    kinds: list[tuple[str, str]] = field(init=False, repr=False)  # (kind, glyph) per file
    haystack: str = field(init=False, repr=False)

    def __post_init__(self):
        self.kinds = [file_kind(p) for p in self.files or []]
        extra = {"image": f"image {self.image and self.image['fmt']}",
                 "color": "color colour",
                 "files": " ".join(kind for kind, _ in self.kinds)}.get(self.kind, "")
        self.haystack = f"{extra} {self.preview}".lower()

    @property
    def mime(self) -> str | None:
        if self.kind == "image":
            return f"image/{self.image['fmt']}"
        if self.kind == "files":
            return "text/uri-list"
        return None  # let wl-copy pick text/plain

    def matches(self, query: list[str]) -> bool:
        return all(term in self.haystack for term in query)


def file_kind(path: Path) -> tuple[str, str]:
    if path.is_dir():
        return "folder", ICON_FOLDER
    ext = path.suffix.lower().lstrip(".")
    for kind, (exts, icon) in FILE_KINDS.items():
        if ext in exts:
            return kind, icon
    return "file", ICON_FILE


def tilde(path: Path) -> str:
    s = str(path)
    home = str(Path.home())
    return "~" + s[len(home):] if s.startswith(home) else s


def classify(line: str) -> Item | None:
    id_, _, preview = line.partition("\t")
    if not id_.isdigit():
        return None
    if m := BINARY.match(preview):
        return Item(line, id_, preview, "image", image=m.groupdict())
    tokens = preview.split()
    if tokens and all(t.startswith("file://") for t in tokens):
        return Item(line, id_, preview, "files", files=[Path(unquote(urlparse(t).path)) for t in tokens])
    if COLOR.match(preview):
        return Item(line, id_, preview.strip(), "color")
    return Item(line, id_, preview, "text")


def run(cmd: list[str], data: bytes | None = None) -> bytes:
    """A command's output (waits for it: worker threads only)."""
    return subprocess.run(cmd, input=data, capture_output=True, env=CHILD_ENV, check=True).stdout


def start(cmd: list[str], data: bytes | None = None) -> None:
    """A command we don't need anything back from, not waited for (the main thread's way)."""
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE if data is not None else subprocess.DEVNULL,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=CHILD_ENV)
    if data is not None:
        proc.stdin.write(data)
        proc.stdin.close()


def load_items() -> list[Item]:
    out = run(["cliphist", "-preview-width", "400", "list"]).decode(errors="replace")
    return [item for line in out.splitlines() if (item := classify(line))]


def focused_monitor_height() -> int:
    for m in hypr.query("monitors") or []:
        if m.get("focused"):
            return int(m["height"] / m["scale"])
    return 1080


def pixbuf(data: bytes) -> GdkPixbuf.Pixbuf:
    """The image in data, scaled down (while decoding) to fit a thumbnail."""
    loader = GdkPixbuf.PixbufLoader()

    def fit(_loader, w, h):
        s = min(THUMB_W / w, THUMB_H / h, 1)
        loader.set_size(max(1, int(w * s)), max(1, int(h * s)))

    loader.connect("size-prepared", fit)
    loader.write(data)
    loader.close()
    return loader.get_pixbuf()


def texture(pb: GdkPixbuf.Pixbuf) -> Gdk.Texture:
    fmt = Gdk.MemoryFormat.R8G8B8A8 if pb.get_has_alpha() else Gdk.MemoryFormat.R8G8B8
    return Gdk.MemoryTexture.new(pb.get_width(), pb.get_height(), fmt, pb.read_pixel_bytes(), pb.get_rowstride())


def thumbnail_bytes(item: Item) -> bytes | None:
    """Image bytes to preview for an item, or None if it has no visual."""
    if item.kind == "image":
        return run(["cliphist", "decode", item.id])
    if item.kind == "files" and len(item.files) == 1 and item.files[0].is_file():
        path = item.files[0]
        kind = item.kinds[0][0]
        if kind == "image":
            return path.read_bytes()
        if kind == "video":
            return run(["ffmpeg", "-v", "error", "-ss", "0.5", "-i", str(path),
                        "-frames:v", "1", "-vf", f"scale={THUMB_W}:-2",
                        "-f", "image2pipe", "-vcodec", "png", "-"])
    return None


def has_visual(item: Item) -> bool:
    return item.kind == "image" or (item.kind == "files" and item.kinds[0][0] in ("image", "video"))


def cache_path(item: Item) -> Path:
    """By id and what cliphist says of the content (size, kind, dimensions): ids start over
    after a `cliphist wipe`, so an id alone could name another image."""
    return CACHE / f"{item.id}-{hashlib.sha1(item.preview.encode()).hexdigest()[:10]}.png"


def cached_thumbnail(item: Item) -> tuple[GdkPixbuf.Pixbuf | None, bool]:
    """The item's thumbnail from the disk cache, made and cached if it isn't there yet
    (the second value: whether it was made now); None if it has no visual. A hit counts
    as recent use."""
    path = cache_path(item)
    try:
        data = path.read_bytes()
        os.utime(path)
        return pixbuf(data), False
    except FileNotFoundError:
        pass
    data = thumbnail_bytes(item)
    if not data:
        return None, False
    pb = pixbuf(data)
    ok, png = pb.save_to_bufferv("png", [], [])
    if ok:
        CACHE.mkdir(parents=True, exist_ok=True)
        tmp = path.with_name(f"{path.name}.{os.getpid()}.tmp")  # swapped in whole: no half-written hits
        tmp.write_bytes(png)
        os.replace(tmp, path)
    return pb, True


def prune_cache() -> None:
    """Keep the CACHE_KEEP most recently shown thumbnails."""
    try:
        files = sorted(CACHE.glob("*.png"), key=lambda p: p.stat().st_mtime)
        for path in files[:-CACHE_KEEP]:
            path.unlink(missing_ok=True)
    except OSError:
        pass


class ClipboardPanel(Panel):
    name = "clipboard"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.items: list[Item] = []
        self.gen = 0              # bumped on every open/close: stale threads and callbacks stop
        self.query: list[str] = []
        self.pending = iter(())   # items without a row yet
        self.filling = None       # the idle building them
        self.pictures: dict[str, Gtk.Picture] = {}   # item id -> its row's thumbnail slot
        self.textures: dict[str, Gdk.Texture] = {}   # item id -> thumbnail, for rows built after it came

    def build(self):
        """The window, once; on_show() fills it on every open."""
        # the whole screen, transparent but for the card, as the launcher's: a click anywhere
        # else closes it (a card-sized layer kept the keyboard while you clicked away)
        win = self.win = layer_window(self.host, "clipboard")
        root = Gtk.Box()
        win.set_child(root)
        # (as a popover's: a click on a bar icon also opens that icon's panel)
        on_click_outside(root, lambda x, y, button: click_off(self, x, y, button), where=True)

        main = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["glass", "padded", "main"])
        main.set_size_request(WIDTH, -1)
        self.presence = Presence(main, origin=(0.5, 0.35))
        self.presence.set_hexpand(True)
        self.presence.set_halign(Gtk.Align.CENTER)
        self.presence.set_valign(Gtk.Align.START)
        root.append(self.presence)

        self.search = Gtk.SearchEntry(css_classes=["search-hero"], placeholder_text="Search clipboard…")
        self.search.connect("search-changed", self.on_search)
        self.search.connect("activate", lambda *_: self.choose(paste=True))
        main.append(self.search)
        main.append(Gtk.Box(css_classes=["divider"]))

        self.listbox = Gtk.ListBox(selection_mode=Gtk.SelectionMode.BROWSE, css_classes=["rows"])
        self.listbox.set_filter_func(self.matches)
        self.listbox.connect("row-activated", lambda _lb, row: self.choose(paste=True, row=row))
        self.empty = Gtk.Label(css_classes=["empty"])
        self.listbox.set_placeholder(self.empty)

        self.scroller = Gtk.ScrolledWindow(
            hscrollbar_policy=Gtk.PolicyType.NEVER,
            min_content_height=LIST_HEIGHT,
            max_content_height=LIST_HEIGHT,
            propagate_natural_height=True,
            child=self.listbox,
        )
        self.glide = Glide(self.scroller)  # arrow keys scroll the selection into view
        main.append(elastic(self.scroller))
        main.append(Gtk.Box(css_classes=["divider"]))

        hint = Gtk.Box(css_classes=["hint"])
        hint.append(Gtk.Label(label=KEY_HINTS, css_classes=["caption"], hexpand=True, xalign=0))
        self.count = Gtk.Label(css_classes=["caption"], xalign=1)
        hint.append(self.count)
        main.append(hint)

    def on_show(self, args):
        # same spot as the launcher: 50px under 20% of the screen; ours has the shadow's
        # room as a CSS margin
        self.presence.set_margin_top(int(focused_monitor_height() * 0.2) + 50 - SHADOW_ROOM[1])
        self.query = []
        self.gen += 1
        self.empty.set_label("")  # nothing to say until the history is in
        self.count.set_label("")
        self.win.set_focus(self.search)
        threading.Thread(target=self.load, args=(self.gen,), daemon=True).start()

    def on_hide(self):
        """Drop the history and its thumbnails: all that waits closed is the empty window."""
        self.gen += 1
        self.stop_filling()
        self.pending = iter(())
        self.glide.stop()
        self.search.set_text("")
        self.listbox.remove_all()
        self.items = []
        self.pictures.clear()
        self.textures.clear()

    # ── loading ───────────────────────────────────────────────────────
    def load(self, gen: int):
        """(worker) cliphist's list, classified, handed to the main thread."""
        try:
            items, error = load_items(), None
        except (subprocess.CalledProcessError, FileNotFoundError) as e:
            items, error = [], f"cliphist failed: {e}"
        GLib.idle_add(self.loaded, gen, items, error, priority=GLib.PRIORITY_DEFAULT)

    def loaded(self, gen: int, items: list[Item], error: str | None):
        if gen != self.gen or not self.shown:  # closed meanwhile
            return GLib.SOURCE_REMOVE
        self.items = items
        self.empty.set_label(error or "Clipboard is empty")
        self.pending = iter(items)
        self.add_rows(FIRST_ROWS)
        self.filling = GLib.idle_add(self.fill, gen)
        self.refresh(jump=True)
        visuals = [item for item in items if has_visual(item)]
        threading.Thread(target=self.load_thumbnails, args=(gen, visuals), daemon=True).start()
        return GLib.SOURCE_REMOVE

    def add_rows(self, n: int | None = None) -> int:
        """Rows for the next n pending items (all of them if None); how many were added."""
        added = 0
        for item in islice(self.pending, n):
            self.listbox.append(self.make_row(item))
            added += 1
        return added

    def fill(self, gen: int):
        """(idle) another chunk of rows, until every item has one."""
        if gen != self.gen or self.add_rows(ROW_CHUNK) < ROW_CHUNK:
            self.filling = None
            return GLib.SOURCE_REMOVE
        return GLib.SOURCE_CONTINUE

    def stop_filling(self):
        if self.filling is not None:
            GLib.source_remove(self.filling)
            self.filling = None

    def finish_rows(self):
        """Every item gets its row now: the filter and the count must see them all."""
        self.stop_filling()
        self.add_rows()

    # ── rows ──────────────────────────────────────────────────────────
    def make_row(self, item: Item) -> Gtk.ListBoxRow:
        """Every row: [icon column] [title / meta / thumbnail]."""
        row = Gtk.ListBoxRow()
        row.item = item
        row.picture = None
        hbox = Gtk.Box(spacing=10)
        vbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2, hexpand=True, valign=Gtk.Align.CENTER)

        def label(text, cls):
            return Gtk.Label(label=text, css_classes=[cls], xalign=0,
                             ellipsize=Pango.EllipsizeMode.END, single_line_mode=True)

        if item.kind == "color":
            icon = Gtk.DrawingArea(css_classes=["swatch"], valign=Gtk.Align.CENTER, halign=Gtk.Align.CENTER)
            rgba = Gdk.RGBA()
            rgba.parse(item.preview)
            icon.set_draw_func(self.draw_swatch, rgba)
            slot = Gtk.Box(css_classes=["glyph"])
            slot.append(icon)
            icon = slot
            vbox.append(label(item.preview, "title"))
        else:
            glyph = ICON_TEXT
            if item.kind == "image":
                glyph = ICON_IMAGE
                i = item.image
                vbox.append(label(f"image · {i['fmt']} · {i['w']}×{i['h']} · {i['size']}", "title"))
            elif item.kind == "files":
                kind, glyph = item.kinds[0]
                name = item.files[0].name + (f"  +{len(item.files) - 1} more" if len(item.files) > 1 else "")
                vbox.append(label(name, "title"))
                vbox.append(label(f"{kind} · {tilde(item.files[0].parent)}", "meta"))
            else:
                vbox.append(label(item.preview, "title"))
            icon = Gtk.Label(label=glyph, css_classes=["glyph"], xalign=0, valign=Gtk.Align.START)

        if item.kind in ("image", "files"):
            row.picture = Gtk.Picture(css_classes=["thumb"], halign=Gtk.Align.START, can_shrink=False, visible=False)
            vbox.append(row.picture)
            self.pictures[item.id] = row.picture
            if (tex := self.textures.get(item.id)) is not None:  # its thumbnail came first
                self.show_thumb(self.gen, item.id, tex)

        hbox.append(icon)
        hbox.append(vbox)
        row.set_child(hbox)
        return row

    @staticmethod
    def draw_swatch(_area, cr, w, h, rgba):
        cr.arc(w / 2, h / 2, min(w, h) / 2, 0, 6.2832)
        cr.set_source_rgba(rgba.red, rgba.green, rgba.blue, rgba.alpha)
        cr.fill_preserve()
        cr.set_source_rgba(1, 1, 1, 0.35)
        cr.set_line_width(1)
        cr.stroke()

    def load_thumbnails(self, gen: int, items: list[Item]):
        """(worker) a texture per item with a visual, in list order (the top rows first),
        each handed to the main thread as it's ready. Touches no widget."""
        made = False
        for item in items:
            if gen != self.gen:  # closed (or reopened) meanwhile
                return
            try:
                pb, fresh = cached_thumbnail(item)
            except Exception:
                continue
            if pb is None:
                continue
            made = made or fresh
            GLib.idle_add(self.show_thumb, gen, item.id, texture(pb))
        if made:
            prune_cache()

    def show_thumb(self, gen: int, item_id: str, tex: Gdk.Texture):
        if gen != self.gen:
            return GLib.SOURCE_REMOVE
        self.textures[item_id] = tex
        picture = self.pictures.get(item_id)
        if picture is not None:
            picture.set_paintable(tex)
            picture.set_visible(True)
        return GLib.SOURCE_REMOVE

    def rows(self):
        child = self.listbox.get_first_child()
        while child:
            if isinstance(child, Gtk.ListBoxRow):
                yield child
            child = child.get_next_sibling()

    def visible_rows(self):
        return [r for r in self.rows() if r.get_child_visible()]

    # ── filtering / selection ─────────────────────────────────────────
    def matches(self, row) -> bool:
        return row.item.matches(self.query)

    def on_search(self, entry):
        self.query = entry.get_text().lower().split()
        self.finish_rows()
        self.listbox.invalidate_filter()
        if self.query:
            self.empty.set_label("No matches")
        self.refresh(jump=True)

    def update_count(self, visible: int):
        total = len(self.items)
        self.count.set_label(f"{visible}/{total}" if self.query else f"{total} items")

    def refresh(self, jump: bool = False):
        visible = self.visible_rows()
        self.update_count(len(visible))
        if jump:  # new search: start at the top without animating
            self.glide.to(0, animate=False)
        self.select(visible[0] if visible else None)

    def select(self, row):
        if row is None:
            self.listbox.unselect_all()
            return
        self.listbox.select_row(row)
        # keep the selected row in view without moving focus off the search box
        ok, bounds = row.compute_bounds(self.listbox)
        if ok:
            self.glide.into_view(bounds.origin.y, bounds.origin.y + bounds.size.height)

    def move(self, step: int):
        visible = self.visible_rows()
        if not visible:
            return
        current = self.listbox.get_selected_row()
        i = visible.index(current) if current in visible else -1
        self.select(visible[max(0, min(len(visible) - 1, i + step))])

    # ── keys / actions ────────────────────────────────────────────────
    def on_key(self, name, state):
        ctrl = state & Gdk.ModifierType.CONTROL_MASK
        shift = state & Gdk.ModifierType.SHIFT_MASK
        if name in ("Down", "Tab") or (ctrl and name == "j"):
            self.move(+1)
        elif name in ("Up", "ISO_Left_Tab") or (ctrl and name == "k"):
            self.move(-1)
        elif name in ("Page_Down", "Page_Up"):
            self.move(6 if name == "Page_Down" else -6)
        elif name in ("Return", "KP_Enter"):
            self.choose(paste=not shift)
        elif name == "Delete" and self.search.get_position() == len(self.search.get_text()):
            self.delete_selected()
        else:
            return False
        return True

    def delete_selected(self):
        row = self.listbox.get_selected_row()
        if not row:
            return
        visible = self.visible_rows()
        i = visible.index(row)
        try:
            start(["cliphist", "delete"], row.item.line.encode())
        except OSError:
            return
        self.items.remove(row.item)
        self.pictures.pop(row.item.id, None)
        self.listbox.remove(row)
        visible.pop(i)
        self.update_count(len(visible))
        self.select(visible[min(i, len(visible) - 1)] if visible else None)

    def choose(self, paste: bool, row=None):
        row = row or self.listbox.get_selected_row()
        if not row:
            return
        done = set()  # the paste waits for the copy and for the window to be gone

        def step(what: str):
            done.add(what)
            if paste and done >= {"copied", "gone"}:
                self.paste()

        threading.Thread(target=self.copy_item, args=(row.item, step), daemon=True).start()
        # paste once it's gone and focus is back on the app
        self.hide(then=(lambda: GLib.timeout_add(PASTE_DELAY_MS, step, "gone")) if paste else None)

    @staticmethod
    def copy_item(item: Item, then):
        """(worker) the entry onto the clipboard; then("copied") on the main thread once it's
        there (a decode that fails copies nothing, so nothing is pasted either)."""
        try:
            data = run(["cliphist", "decode", item.id])
        except (subprocess.CalledProcessError, OSError):
            return
        copy = ["wl-copy"] + (["--type", item.mime] if item.mime else [])
        # wl-copy forks and keeps serving the clipboard on its own
        subprocess.run(copy, input=data, env=CHILD_ENV)
        GLib.idle_add(then, "copied")

    @staticmethod
    def paste():
        start(["wtype", "-M", "ctrl", "-k", "v", "-m", "ctrl"])
