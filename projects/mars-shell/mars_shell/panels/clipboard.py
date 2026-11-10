"""mars-clipboard: searchable, scrollable clipboard history (cliphist backend).
It lives in mars-shell (projects/mars-shell), which imports this file and runs
ClipboardPanel; `mars-clipboard` asks it to toggle (SUPER+V calls mars-shell directly).

  type        filter (all words must match; try "image", "video", "color")
  ↑ ↓ / Tab   move            Enter        paste into the focused window
  Ctrl+J/K    move            Shift+Enter  copy only
  PgUp/PgDn   jump            Delete       remove entry (when search cursor is at end)
  Esc         close

SUPER+V again while it's open closes it, so one key toggles it.
The history is read fresh on every open, and dropped (thumbnails too) on close.
Copied files (e.g. screen recordings) are re-copied as files (text/uri-list),
images with their image type, so pasting gives the same thing as the original.
Colors come from ~/.config/mars/theme/colors.css (mars-theme).
"""

import json
import os
import re
import subprocess
import threading
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import unquote, urlparse

import gi


gi.require_version("GdkPixbuf", "2.0")
gi.require_version("Pango", "1.0")
from gi.repository import Gdk, GdkPixbuf, GLib, Gtk, Pango

from mars_shell.shared.elastic import elastic
from mars_shell.shared.motion import Presence
from mars_shell.shared.window import layer_window, set_margin
from mars_shell.panel import Panel

CHILD_ENV = {k: v for k, v in os.environ.items() if k != "LD_PRELOAD"}
WIDTH = 840  # includes the 20px CSS margins -> 800px box, same as anyrun
LIST_HEIGHT = 339  # fixed, so the box is 465px tall like anyrun (126px of it is search/footer)
THUMB_W, THUMB_H = 320, 140
SCROLL_MS = 160       # arrow-key scroll animation
PASTE_DELAY_MS = 120  # let focus return to the previous window before Ctrl+V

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

# One horizontal inset (16px) for the search icon, row icons and footer, and
# equal vertical rhythm top and bottom, so everything lines up in one column.
CSS = """
.main   { padding: 10px; margin: 20px; }  /* a shared .glass; rows nest in its corners; the margin is the shadow's room */
.thumb  { border-radius: 6px; margin-top: 6px; }
.swatch { min-width: 16px; min-height: 16px; margin: 0 3px; border-radius: 99px; }

.footer       { min-height: 22px; padding: 0 16px; margin: 0; }
.footer label { font-size: 11px; color: alpha(@fg, 0.5); }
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

    @property
    def haystack(self) -> str:
        extra = {"image": f"image {self.image and self.image['fmt']}",
                 "color": "color colour",
                 "files": " ".join(file_kind(p)[0] for p in self.files or [])}.get(self.kind, "")
        return f"{extra} {self.preview}".lower()

    @property
    def mime(self) -> str | None:
        if self.kind == "image":
            return f"image/{self.image['fmt']}"
        if self.kind == "files":
            return "text/uri-list"
        return None  # let wl-copy pick text/plain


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
    return subprocess.run(cmd, input=data, capture_output=True, env=CHILD_ENV, check=True).stdout


def load_items() -> list[Item]:
    out = run(["cliphist", "-preview-width", "400", "list"]).decode(errors="replace")
    return [item for line in out.splitlines() if (item := classify(line))]


def focused_monitor_height() -> int:
    try:
        mons = json.loads(run(["hyprctl", "monitors", "-j"]))
        m = next(m for m in mons if m.get("focused"))
        return int(m["height"] / m["scale"])
    except Exception:
        return 1080


def thumbnail(data: bytes) -> Gdk.Texture:
    loader = GdkPixbuf.PixbufLoader()

    def fit(_loader, w, h):
        s = min(THUMB_W / w, THUMB_H / h, 1)
        loader.set_size(max(1, int(w * s)), max(1, int(h * s)))

    loader.connect("size-prepared", fit)
    loader.write(data)
    loader.close()
    pb = loader.get_pixbuf()
    fmt = Gdk.MemoryFormat.R8G8B8A8 if pb.get_has_alpha() else Gdk.MemoryFormat.R8G8B8
    return Gdk.MemoryTexture.new(pb.get_width(), pb.get_height(), fmt, pb.read_pixel_bytes(), pb.get_rowstride())


def thumbnail_bytes(item: Item) -> bytes | None:
    """Image bytes to preview for an item, or None if it has no visual."""
    if item.kind == "image":
        return run(["cliphist", "decode", item.id])
    if item.kind == "files" and len(item.files) == 1 and item.files[0].is_file():
        path = item.files[0]
        kind = file_kind(path)[0]
        if kind == "image":
            return path.read_bytes()
        if kind == "video":
            return run(["ffmpeg", "-v", "error", "-ss", "0.5", "-i", str(path),
                        "-frames:v", "1", "-vf", f"scale={THUMB_W}:-2",
                        "-f", "image2pipe", "-vcodec", "png", "-"])
    return None


class ClipboardPanel(Panel):
    name = "clipboard"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.items: list[Item] = []
        self.gen = 0              # bumped on every open/close: stale thumbnail threads stop
        self.query: list[str] = []
        self.scroll_anim = None   # (start, target, t0)
        self.scroll_tick = None

    def build(self):
        """The window, once; on_show() fills it on every open."""
        win = self.win = layer_window(self.host, "clipboard", anchors="t")

        main = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["glass", "main"])
        main.set_size_request(WIDTH, -1)
        self.presence = Presence(main, origin=(0.5, 0.35))
        win.set_child(self.presence)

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
        main.append(elastic(self.scroller))
        main.append(Gtk.Box(css_classes=["divider"]))

        footer = Gtk.Box(css_classes=["footer"])
        footer.append(Gtk.Label(label=KEY_HINTS, hexpand=True, xalign=0))
        self.count = Gtk.Label(xalign=1)
        footer.append(self.count)
        main.append(footer)

    def on_show(self, args):
        # same spot as anyrun: its layer sits at 20% with 50px padding; ours has a 20px CSS margin
        set_margin(self.win, "t", int(focused_monitor_height() * 0.2) + 50 - 20)
        self.query = []
        try:
            self.items = load_items()
            self.empty.set_label("Clipboard is empty")
        except (subprocess.CalledProcessError, FileNotFoundError) as e:
            self.items = []
            self.empty.set_label(f"cliphist failed: {e}")
        for item in self.items:
            self.listbox.append(self.make_row(item))
        self.win.set_focus(self.search)
        self.refresh(jump=True)
        self.gen += 1
        threading.Thread(target=self.load_thumbnails, args=(self.gen,), daemon=True).start()

    def on_hide(self):
        """Drop the history and its thumbnails: all that waits closed is the empty window."""
        self.gen += 1
        self.scroll_anim = None
        self.search.set_text("")
        self.listbox.remove_all()
        self.items = []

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
                kind, glyph = file_kind(item.files[0])
                name = item.files[0].name + (f"  +{len(item.files) - 1} more" if len(item.files) > 1 else "")
                vbox.append(label(name, "title"))
                vbox.append(label(f"{kind} · {tilde(item.files[0].parent)}", "meta"))
            else:
                vbox.append(label(item.preview, "title"))
            icon = Gtk.Label(label=glyph, css_classes=["glyph"], xalign=0, valign=Gtk.Align.START)

        if item.kind in ("image", "files"):
            row.picture = Gtk.Picture(css_classes=["thumb"], halign=Gtk.Align.START, can_shrink=False, visible=False)
            vbox.append(row.picture)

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

    def load_thumbnails(self, gen: int):
        for row in list(self.rows()):
            if gen != self.gen:  # closed (or reopened) meanwhile
                return
            if row.picture is None:
                continue
            try:
                data = thumbnail_bytes(row.item)
                texture = thumbnail(data) if data else None
            except Exception:
                continue
            if texture:
                GLib.idle_add(self.show_thumb, row.picture, texture)

    @staticmethod
    def show_thumb(picture, texture):
        picture.set_paintable(texture)
        picture.set_visible(True)
        return False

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
        return all(term in row.item.haystack for term in self.query)

    def on_search(self, entry):
        self.query = entry.get_text().lower().split()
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
            self.scroll_anim = None
            self.scroller.get_vadjustment().set_value(0)
        self.select(visible[0] if visible else None)

    def select(self, row):
        if row is None:
            self.listbox.unselect_all()
            return
        self.listbox.select_row(row)
        # keep the selected row in view without moving focus off the search box
        ok, bounds = row.compute_bounds(self.listbox)
        if not ok:
            return
        adj = self.scroller.get_vadjustment()
        view = self.scroll_anim[1] if self.scroll_anim else adj.get_value()  # where we're heading
        top, bottom = bounds.origin.y, bounds.origin.y + bounds.size.height
        if top < view:
            self.scroll_to(top)
        elif bottom > view + adj.get_page_size():
            self.scroll_to(bottom - adj.get_page_size())

    def scroll_to(self, target: float):
        """Ease the list to `target` (ease-out cubic) instead of jumping."""
        adj = self.scroller.get_vadjustment()
        target = max(adj.get_lower(), min(target, adj.get_upper() - adj.get_page_size()))
        clock = self.scroller.get_frame_clock()
        if clock is None:
            adj.set_value(target)
            return
        self.scroll_anim = (adj.get_value(), target, clock.get_frame_time())
        if self.scroll_tick is None:
            self.scroll_tick = self.scroller.add_tick_callback(self.on_scroll_tick)

    def on_scroll_tick(self, _widget, clock):
        if self.scroll_anim is None:
            self.scroll_tick = None
            return GLib.SOURCE_REMOVE
        start, target, t0 = self.scroll_anim
        t = min(1.0, (clock.get_frame_time() - t0) / (SCROLL_MS * 1000))
        self.scroller.get_vadjustment().set_value(start + (target - start) * (1 - (1 - t) ** 3))
        if t >= 1.0:
            self.scroll_anim = self.scroll_tick = None
            return GLib.SOURCE_REMOVE
        return GLib.SOURCE_CONTINUE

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
            run(["cliphist", "delete"], row.item.line.encode())
        except subprocess.CalledProcessError:
            return
        self.items.remove(row.item)
        self.listbox.remove(row)
        visible.pop(i)
        self.update_count(len(visible))
        self.select(visible[min(i, len(visible) - 1)] if visible else None)

    def choose(self, paste: bool, row=None):
        row = row or self.listbox.get_selected_row()
        if not row:
            return
        item = row.item
        try:
            data = run(["cliphist", "decode", item.id])
        except subprocess.CalledProcessError:
            self.hide()
            return
        copy = ["wl-copy"] + (["--type", item.mime] if item.mime else [])
        # wl-copy forks and keeps serving the clipboard on its own
        subprocess.run(copy, input=data, env=CHILD_ENV)
        # paste once it's gone and focus is back on the app
        self.hide(then=(lambda: GLib.timeout_add(PASTE_DELAY_MS, self.paste)) if paste else None)

    @staticmethod
    def paste():
        subprocess.run(["wtype", "-M", "ctrl", "-k", "v", "-m", "ctrl"], env=CHILD_ENV)
        return False
