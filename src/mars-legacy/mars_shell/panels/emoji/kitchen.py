"""Emoji Kitchen: mix two emoji into a sticker (Gboard's). A mixin for EmojiPanel.
The mashup list is big (11 MB), so it's loaded only while the Kitchen tab is in use and
let go when the picker closes."""

import os
import subprocess
import sys
import threading
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from gi.repository import GdkPixbuf, GLib, Gdk

from .data import KITCHEN_CACHE, KITCHEN_IMG, KITCHEN_LIST, Emoji, Mix, norm
from .style import CELL

ROOT = str(Path(__file__).resolve().parents[3])  # what PYTHONPATH needs for mars_shell
TYPE_DELAY_MS = 60  # after the picker is gone: let focus return to the app before pasting

class Kitchen:
    """See the module docstring."""

    def ensure_kitchen(self):
        """Load the mashup list (in a thread); fetch it first if it's not cached yet."""
        if self.kitchen is not None or self.kitchen_loading:
            return
        self.kitchen_loading = True
        self.kitchen_msg = ("Getting the Emoji Kitchen list…\n(one time, ~100MB download)"
                            if not KITCHEN_LIST.exists() else "Loading…")

        def work():
            if not KITCHEN_LIST.exists():
                # (the host keeps PYTHONPATH out of what it starts: give this one its own)
                subprocess.run([sys.executable, "-m", "mars_shell.panels.emoji", "--update-kitchen"],
                               env={**os.environ, "PYTHONPATH": ROOT})
            # one UTF-8 block per emoji, decoded and split only for the emoji being mixed
            # (as str, any text with an emoji in it costs 4 bytes a character: 11MB -> 44MB)
            try:
                with open(KITCHEN_LIST, "rb") as f:
                    table = {}
                    for line in f:
                        key, _, blob = line.rstrip(b"\n").partition(b"\t")
                        table[key.decode()] = blob
            except (OSError, ValueError):
                table = None
            GLib.idle_add(done, table)

        def done(table):
            self.kitchen_loading = False
            if table is None:
                self.kitchen_msg = "Couldn't get the Emoji Kitchen list\n(no internet?)"
            self.kitchen = table if self.shown else None  # closed meanwhile: don't hold 11 MB
            if self.tab == "kitchen" and self.shown:
                self.refresh()
            return GLib.SOURCE_REMOVE
        threading.Thread(target=work, daemon=True).start()
        if self.tab == "kitchen":
            self.refresh()

    @staticmethod
    def sticker_file(path: str) -> Path:
        return KITCHEN_CACHE / (path.replace("/", "_") + ".png")

    def download_sticker(self, path: str) -> Path | None:
        f = self.sticker_file(path)
        if not f.exists():
            try:
                KITCHEN_CACHE.mkdir(parents=True, exist_ok=True)
                with urllib.request.urlopen(KITCHEN_IMG.format(path), timeout=8) as r:
                    data = r.read()
                tmp = f.with_suffix(".tmp")
                tmp.write_bytes(data)
                tmp.replace(f)
            except OSError:
                return None
        return f

    def fetch_sticker(self, path: str):
        """Thumbnail for a sticker cell: from disk, else downloaded; shown when it arrives."""
        if path in self.sticker_pending:
            return
        self.sticker_pending.add(path)

        def work():
            f = self.download_sticker(path)
            try:
                pb = GdkPixbuf.Pixbuf.new_from_file_at_size(str(f), CELL * 2, CELL * 2) if f else None
            except GLib.Error:
                pb = None
            GLib.idle_add(show, pb)

        def show(pb):
            self.sticker_pending.discard(path)
            if pb is None:
                return GLib.SOURCE_REMOVE
            tex = Gdk.Texture.new_for_pixbuf(pb)
            self.stickers[path] = tex
            for box in self.bound.values():
                if box.row.kind == "mix" and "mix" in box.lines:
                    for cell in box.lines["mix"][1]:
                        if cell.key == path:
                            cell.set_from_paintable(tex)
            return GLib.SOURCE_REMOVE
        if self.sticker_pool is None:
            self.sticker_pool = ThreadPoolExecutor(6)
        self.sticker_pool.submit(work)

    def open_kitchen(self, base: Emoji | None):
        self.tab = "kitchen"
        self.kitchen_base = base
        self.query = []
        self.search.set_text("")
        self.ensure_kitchen()
        self.refresh()
        self.search.grab_focus()

    def kitchen_has(self, e: Emoji) -> bool:
        return self.kitchen is None or norm(e.base) in self.kitchen  # unknown until loaded: offer it

    def paste_sticker(self, mix: Mix, copy: bool):
        """Stickers are images: put the PNG on the clipboard and paste it (Ctrl+V), the way
        Gboard sends them; chat apps take it as an image."""
        f = self.download_sticker(mix.path)
        if f is None:
            self.hint.set_label("couldn't download it")
            return
        with open(f, "rb") as data:  # wl-copy forks and keeps serving it
            subprocess.run(["wl-copy", "--type", "image/png"], stdin=data)
        if copy:
            self.hide()
        else:
            paste = ["wtype", "-M", "ctrl", "-k", "v", "-m", "ctrl"]
            self.hide(then=lambda: GLib.timeout_add(TYPE_DELAY_MS, lambda: subprocess.run(paste) and False))

    def drop_kitchen(self):
        """The picker closed: let go of the mashup list, the sticker textures and their
        threads (all loaded again when needed; the stickers stay on disk)."""
        if not self.kitchen_loading:
            self.kitchen = None
        self.kitchen_base = None
        self.stickers.clear()
        if self.sticker_pool is not None and not self.sticker_pending:
            self.sticker_pool.shutdown(wait=False)
            self.sticker_pool = None
