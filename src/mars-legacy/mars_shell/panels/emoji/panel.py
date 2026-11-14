"""The emoji picker's panel: the card, its search, tabs and keys, and what a pick does.
grid.py has the rows and the selection, kitchen.py the stickers (mixins of this class)."""

import os
import socket as socketlib
import subprocess
import sys
import threading
import time
from pathlib import Path

import cairo
from gi.repository import Gdk, Gio, GLib, Gtk, Pango

from mars_shell.panel import Panel
from mars_shell.shared.elastic import elastic
from mars_shell.shared.motion import FADE, Glide, Presence
from mars_shell.shared.window import layer_window, set_keyboard, set_margin, set_monitor

from .data import (ALL, DATA, FREQUENT, GROUPS, KAOMOJI, KAOMOJI_DATA, KITCHEN, Emoji, Mix, count_use, load_emoji,
                   load_kaomoji, norm, save_state, shared_state, words)
from .grid import Grid, Row
from .kitchen import Kitchen
from .place import placement
from .style import CSS, LIST_HEIGHT, PAD_L, PAD_T, POP_H, POP_W

CARET_SOCK = Path(os.environ.get("XDG_RUNTIME_DIR", "/tmp")) / "mars-caret.sock"  # src/mars-caret
TYPE_DELAY_MS = 60   # after the picker is gone: let focus return to the app before typing
LEAVE_S = FADE[0]    # about how long the card takes to leave: its fade (Presence's FADE spring)
EVERYWHERE = cairo.Region(cairo.RectangleInt(0, 0, 1 << 15, 1 << 15))


def log(msg: str) -> None:
    print(f"mars-emoji: {msg}", file=sys.stderr, flush=True)


class EmojiPanel(Grid, Kitchen, Panel):
    """Opens under the text caret and grows out of it (Presence, from that point), like a
    popover. A full-screen catcher layer underneath closes it on a click anywhere else."""
    name = "emoji"
    css = CSS
    on_pick = None      # asked for one (ask()): it's handed to this, not typed
    at_pointer = False  # asked by a click: it opens at the pointer, not at the caret
    hidden_tabs = frozenset()  # what one asked for can't be (ask()): a mix is a sticker, a kaomoji isn't an emoji

    # ── build ─────────────────────────────────────────────────────────
    def build(self):
        self.state = shared_state()
        self.load_error = None
        try:
            self.emoji = load_emoji()
        except (OSError, ValueError) as e:
            self.emoji = []
            self.load_error = f"Couldn't read {DATA.name}"
            log(f"{DATA}: {e}")
        self.by_base = {e.base: e for e in self.emoji}
        self.by_norm = {norm(e.base): e for e in self.emoji}
        try:
            self.kaomoji = load_kaomoji()
        except (OSError, ValueError) as e:
            self.kaomoji = []
            log(f"{KAOMOJI_DATA}: {e}")
        self.kitchen: dict[str, bytes] | None = None  # norm(emoji) -> b"partner=path partner=path ..."
        self.kitchen_loading = False
        self.kitchen_msg = ""
        self.kitchen_base: Emoji | None = None
        self.stickers = {}                        # sticker path -> Gdk.Texture
        self.sticker_pending: set[str] = set()
        self.sticker_pool = None                  # a ThreadPoolExecutor, once a sticker is wanted
        self.query: list[str] = []
        self.tab = "all"
        self.flat: list[tuple[Emoji, str]] = []   # every visible emoji, in order
        self.where: list[tuple[int, int]] = []    # flat index -> (row index, column)
        self.rows: list[Row] = []
        self.sel = 0
        self.bound: dict[int, Gtk.Widget] = {}    # row index -> its widget, while on screen
        self.tray: list[tuple[Emoji, str]] = []   # picked with Ctrl, typed together on Enter
        self.strip_for = None                     # flat index the tone strip is open for
        self.long_pressed = False
        self.strip_pos = 0

        # Underneath: transparent, full screen, so a click anywhere outside closes it. An
        # overlay (over a fullscreen app too), kept under the card by a layer rule (windows.lua).
        self.catcher = layer_window(self.host, "emoji-catcher", keyboard="none")
        self.catcher.add_css_class("catcher")  # (drawn, so it maps: theme.py)
        self.catcher.set_child(Gtk.Box())
        click = Gtk.GestureClick(button=0)
        click.connect("pressed", lambda *_: self.hide())
        self.catcher.add_controller(click)

        # The card: its own surface, sized to fit, placed by margins from the top left.
        win = self.win = layer_window(self.host, "emoji", anchors="tl")
        pop = self.pop = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["glass", "padded", "main"])
        self.presence = Presence(pop)
        win.set_child(self.presence)
        self.overlay = Gtk.Overlay()   # for the skin tone strip
        content = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.overlay.set_child(content)
        pop.append(self.overlay)

        self.search = Gtk.SearchEntry(css_classes=["search-field"], placeholder_text="Search")
        self.search.connect("search-changed", self.on_search)
        self.search.connect("activate", lambda *_: self.choose())
        content.append(self.search)

        # list of rows (headers + emoji lines), with a sticky copy of the current header on top
        factory = Gtk.SignalListItemFactory()
        factory.connect("setup", self.setup_row)
        factory.connect("bind", self.bind_row)
        factory.connect("unbind", self.unbind_row)
        self.store = Gio.ListStore(item_type=Row)
        self.listview = Gtk.ListView(model=Gtk.NoSelection(model=self.store), factory=factory, can_focus=False)
        # EXTERNAL: no built-in scrollbar; it'd sit under the sticky header. Ours goes on top.
        self.scroller = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER,
                                           vscrollbar_policy=Gtk.PolicyType.EXTERNAL, child=self.listview,
                                           min_content_height=LIST_HEIGHT, max_content_height=LIST_HEIGHT)
        self.glide = Glide(self.scroller)  # the selection, scrolled into view (grid.py)
        vadj = self.scroller.get_vadjustment()
        vadj.connect("value-changed", self.on_scrolled)
        self.sticky = Gtk.Label(css_classes=["header", "sticky"], xalign=0, valign=Gtk.Align.START,
                                can_target=False)
        self.scrollbar = Gtk.Scrollbar(orientation=Gtk.Orientation.VERTICAL, adjustment=vadj,
                                       halign=Gtk.Align.END)
        self.scrollbar_fade = 0
        list_overlay = Gtk.Overlay(child=self.scroller)
        list_overlay.add_overlay(self.sticky)
        list_overlay.add_overlay(self.scrollbar)
        self.empty = Gtk.Label(css_classes=["empty"])
        self.body = Gtk.Stack()
        self.body.add_named(elastic(self.scroller, around=list_overlay), "list")
        self.body.add_named(self.empty, "empty")
        content.append(self.body)

        status = Gtk.Box(css_classes=["status"], spacing=6)
        self.sel_name = Gtk.Label(css_classes=["meta"], xalign=0, hexpand=True,
                                  ellipsize=Pango.EllipsizeMode.END, single_line_mode=True)
        self.tray_label = Gtk.Label(css_classes=["tray"], xalign=0, hexpand=True, visible=False,
                                    ellipsize=Pango.EllipsizeMode.START, single_line_mode=True)
        self.hint = Gtk.Label(css_classes=["caption"], xalign=1)
        status.append(self.sel_name)
        status.append(self.tray_label)
        status.append(self.hint)
        content.append(status)

        tabs = Gtk.Box(css_classes=["tabs"], homogeneous=True)
        self.tab_buttons = {}
        for key, icon, title in [FREQUENT, ALL, *GROUPS, KAOMOJI, KITCHEN]:
            b = Gtk.Button(label=icon, tooltip_text=title, css_classes=["bare"], can_focus=False,
                           focus_on_click=False)
            if key in ("frequent", "all"):
                b.add_css_class("sym")
            elif key == "kaomoji":
                b.add_css_class("kao-tab")
            b.connect("clicked", lambda _b, k=key: self.set_tab(k))
            tabs.append(b)
            self.tab_buttons[key] = b
        content.append(tabs)

        # skin tone strip (hidden until asked for)
        self.strip = Gtk.Box(css_classes=["glass", "packed", "tones"], halign=Gtk.Align.START, valign=Gtk.Align.START, visible=False)
        self.strip_cells = []
        for i in range(6):
            lab = Gtk.Label()
            click = Gtk.GestureClick(button=0)
            click.connect("released", self.on_strip_click, i)
            lab.add_controller(click)
            hover = Gtk.EventControllerMotion()
            hover.connect("enter", lambda *_a, i=i: self.strip_select(i))
            lab.add_controller(hover)
            self.strip.append(lab)
            self.strip_cells.append(lab)
        self.overlay.add_overlay(self.strip)

        outside = Gtk.GestureClick(button=0)  # the transparent shadow margin counts as outside
        outside.connect("pressed", self.on_window_click)
        win.add_controller(outside)
        self.refresh()

    def on_preload(self):
        """Draw one invisible frame at the host's startup, so the first Super+. doesn't pay
        for loading the emoji font and rendering the first picture (~250ms). Nearly
        transparent (GTK skips drawing fully transparent widgets, which would warm
        nothing), off screen, no keyboard, click-through."""
        set_keyboard(self.win, "none")
        self.pop.set_opacity(0.01)
        self.pop.add_css_class("warm")
        set_margin(self.win, "l", -2 * POP_W)
        for w in (self.catcher, self.win):  # the catcher's first map costs ~140ms too
            w.present()
            w.get_surface().set_input_region(cairo.Region())

        def done(clock):
            clock.disconnect(handler)
            self.presence.render_picture()  # the first one also sets up render_texture (~60ms)
            GLib.idle_add(finish)

        def finish():
            if not self.shown:  # Super+. could have come in meanwhile
                self.win.set_visible(False)
                self.catcher.set_visible(False)
            self.pop.set_opacity(1)
            self.pop.remove_css_class("warm")
            for w in (self.catcher, self.win):
                w.get_surface().set_input_region(EVERYWHERE)
            set_keyboard(self.win, "exclusive")
            return GLib.SOURCE_REMOVE
        handler = self.win.get_frame_clock().connect("after-paint", done)

    # ── show / hide ───────────────────────────────────────────────────
    def ask(self, on_pick, text: bool = False) -> None:
        """One emoji for whoever asks: on_pick(emoji) once it's picked, instead of typing it;
        it opens at the pointer. Put away without one: nothing. No Kitchen (its mixes are
        stickers); text (for a message, not a reaction): kaomoji too."""
        if self.shown:
            self.hide()
        self.on_pick, self.at_pointer = on_pick, True
        self.hidden_tabs = frozenset({"kitchen"} if text else {"kitchen", "kaomoji"})
        self.show([])

    def on_show(self, _args):
        for key, button in self.tab_buttons.items():  # (built by now: the first show builds them)
            button.set_visible(key not in self.hidden_tabs)
        if self.tab in self.hidden_tabs:  # (opened again before the last close reset it: on_left)
            self.set_tab("all")
        self.update_status()  # (its hints are for picking one, or for typing)
        connector, x, y, (ox, oy) = placement(POP_W, POP_H, typed=not self.at_pointer)
        for w in (self.win, self.catcher):
            set_monitor(w, connector)
        set_margin(self.win, "l", x - PAD_L)
        set_margin(self.win, "t", y - PAD_T)
        self.presence.set_origin_px(PAD_L + ox, PAD_T + oy)  # grow out of the caret (or the pointer)
        surface = self.win.get_surface()
        if surface:  # (made click-through by the last hide)
            surface.set_input_region(EVERYWHERE)
        self.catcher.present()
        self.win.set_focus(self.search)

    def hide(self, then=None):
        """Leave (click-through meanwhile, so a click lands on the app), then `then`."""
        if not self.shown:
            return
        self.on_pick, self.at_pointer = None, False
        self.hidden_tabs = frozenset()
        self.close_strip()
        self.tray.clear()
        self.kitchen_base = None
        self.catcher.set_visible(False)
        surface = self.win.get_surface()
        if surface:
            surface.set_input_region(cairo.Region())
        super().hide(then)

    def on_left(self):
        """Back to a fresh All view while still mapped, so ListView recycles its ~10
        on-screen rows; done unmapped it has no viewport and rebuilds all ~230 rows (~40ms)
        on every open. Nothing is drawn in between, so the reset isn't seen."""
        if self.scrollbar_fade:
            GLib.source_remove(self.scrollbar_fade)
            self.scrollbar_fade = 0
        self.scrollbar.remove_css_class("visible")
        self.tab, self.query = "all", []
        self.search.set_text("")  # its debounced search-changed sees an unchanged query: no-op
        self.refresh()

    def on_hide(self):
        self.drop_kitchen()

    def on_window_click(self, _gesture, _n, x, y):
        ok, b = self.pop.compute_bounds(self.win)
        if ok and not (b.origin.x <= x <= b.origin.x + b.size.width and b.origin.y <= y <= b.origin.y + b.size.height):
            self.hide()

    # ── tabs / search ─────────────────────────────────────────────────
    def on_search(self, entry):
        query = words(entry.get_text())
        if query != self.query:  # the debounced signal also fires after hide() clears the box
            self.query = query
            self.refresh()

    def set_tab(self, key: str):
        if key in self.hidden_tabs:
            return
        if key == "kitchen":
            self.open_kitchen(None)  # also: Kitchen again goes back to picking the first emoji
            return
        self.tab = key
        self.kitchen_base = None
        if self.search.get_text():
            self.query = []
            self.search.set_text("")
        self.refresh()
        self.search.grab_focus()

    def cycle_tab(self, step: int):
        keys = [k for k in self.tab_buttons if k not in self.hidden_tabs]
        i = keys.index(self.tab) if not self.query else (0 if step > 0 else 1)
        self.set_tab(keys[(i + step) % len(keys)])

    # ── keys ──────────────────────────────────────────────────────────
    def on_key(self, name, state):
        ctrl = bool(state & Gdk.ModifierType.CONTROL_MASK)
        shift = bool(state & Gdk.ModifierType.SHIFT_MASK)
        enter = name in ("Return", "KP_Enter")
        if self.strip_for is not None:  # the tone strip has the keys while it's open
            if name in ("Left", "Right"):
                self.strip_select(self.strip_pos + (1 if name == "Right" else -1))
                return True
            if enter:
                self.pick_tone(add=ctrl, copy=shift)
                return True
            self.close_strip()
            if name == "Escape" or (ctrl and name in ("t", "T")):
                return True
        if name == "Escape":
            return False  # Panel closes it
        if name in ("Left", "Right"):
            self.select(self.sel + (1 if name == "Right" else -1))
        elif name in ("Up", "Down"):
            self.move_vertical(1 if name == "Down" else -1)
        elif name in ("Page_Up", "Page_Down"):
            self.move_vertical(6 if name == "Page_Down" else -6)
        elif name in ("Tab", "ISO_Left_Tab"):
            self.cycle_tab(-1 if name == "ISO_Left_Tab" or shift else +1)
        elif ctrl and name in ("t", "T"):
            self.open_strip()
        elif ctrl and name in ("k", "K") and "kitchen" not in self.hidden_tabs and self.flat \
                and isinstance(self.flat[self.sel][0], Emoji):
            self.open_kitchen(self.flat[self.sel][0])
        elif name == "BackSpace" and self.kitchen_base and not self.search.get_text() and not self.tray:
            self.open_kitchen(None)
        elif enter:
            self.choose(add=ctrl, copy=shift)
        elif name == "BackSpace" and self.tray and not self.search.get_text():
            self.tray.pop()
            self.update_status()
        else:
            return False
        return True

    # ── output ────────────────────────────────────────────────────────
    def choose(self, add: bool = False, copy: bool = False):
        """Type the selected emoji (plus any picked with Ctrl before it), or with `add`
        just collect it and stay open."""
        if not self.flat:
            return
        picked = self.flat[self.sel]
        if self.tab == "kitchen" and self.kitchen_base is None:  # picked the first emoji to mix
            self.open_kitchen(picked[0])
            return
        if isinstance(picked[0], Mix):
            if self.on_pick is None:  # (a sticker is pasted; one asked for is an emoji)
                self.paste_sticker(picked[0], copy)
            return
        if add and self.on_pick is None:
            self.tray.append(picked)
            self.update_status()
            return
        items = [*self.tray, picked]
        now = time.time()
        for item, _ in items:
            if isinstance(item, Emoji):
                count_use(self.state, item.base, now)
        save_state(self.state)
        text = "".join(g for _, g in items)
        if self.on_pick is not None:
            on_pick = self.on_pick
            self.hide()
            on_pick(picked[1])
            return
        if copy:
            subprocess.run(["wl-copy", "--", text])  # wl-copy forks and keeps serving it
            self.hide()
        else:
            self.type_text(text)
            self.hide()

    def type_text(self, text: str):
        """Ask mars-caret to commit `text` into the app's text field once focus is back on
        it (it answers "ok", or "no" if no field activates soon); else type it with wtype,
        no sooner than the picker has closed."""
        ready = time.monotonic() + LEAVE_S + TYPE_DELAY_MS / 1000 + 0.05

        def run():
            try:
                with socketlib.socket(socketlib.AF_UNIX, socketlib.SOCK_STREAM) as s:
                    s.settimeout(2)
                    s.connect(str(CARET_SOCK))
                    s.sendall(text.encode())
                    s.shutdown(socketlib.SHUT_WR)
                    if s.recv(8).startswith(b"ok"):
                        return
            except OSError:
                pass
            time.sleep(max(0.0, ready - time.monotonic()))
            subprocess.run(["wtype", "--", text])
        threading.Thread(target=run, daemon=True).start()
