"""The picker's grid: a ListView of lines (section headers, and lines of emoji, kaomoji
or stickers), the selection moving across it, the sticky header and scroll indicator,
and the skin tone strip. A mixin for EmojiPanel (panel.py), which owns the widgets."""

import bisect
import time

from gi.repository import GLib, GObject, Gdk, Gtk, Pango

from .data import FREQUENT, FREQUENT_MAX, GROUPS, Emoji, Mix, frecency, norm, save_state, score
from .style import CELL, COLS, HEADER, KAO_COLS, ROW_H

class Row(GObject.Object):
    """One line of the list: kind "header", or a line of "emoji", "kao" or "mix" (stickers)."""

    def __init__(self, index: int, section: str, kind: str, start: int = 0, cells=()):
        super().__init__()
        self.index, self.section, self.kind = index, section, kind
        self.header = kind == "header"
        self.start = start          # flat index of the first cell
        self.cells = list(cells)    # [(Emoji, glyph)], [(Kao, text)] or [(Mix, path)]



class Grid:
    """Rows, selection and tones; see the module docstring."""

    def setup_row(self, _factory, li):
        """One widget per on-screen line; it has all three kinds of line and shows the one
        its Row needs: COLS emoji, KAO_COLS kaomoji, or COLS kitchen stickers."""
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        box.header = Gtk.Label(css_classes=["header"], xalign=0)
        box.append(box.header)
        box.lines = {}  # kind -> (line, cells), made the first time this widget shows that kind
        li.set_child(box)

    def line_of(self, box, kind: str):
        if kind not in box.lines:
            line = Gtk.Box(homogeneous=kind == "kao")
            cells = []
            for col in range(KAO_COLS if kind == "kao" else COLS):
                if kind == "emoji":
                    cell = Gtk.Label(css_classes=["cell"])
                elif kind == "kao":  # max_width_chars=1: natural width ~0, so it can't widen the popover
                    cell = Gtk.Label(css_classes=["kao"], ellipsize=Pango.EllipsizeMode.END,
                                     single_line_mode=True, max_width_chars=1)
                else:  # an Image's natural size is pixel_size, not the (larger) sticker texture
                    cell = Gtk.Image(css_classes=["mix"], pixel_size=CELL - 6)
                    cell.key = None
                cell.col = col
                self.add_cell_controllers(cell)
                line.append(cell)
                cells.append(cell)
            box.append(line)
            box.lines[kind] = (line, cells)
        return box.lines[kind]

    def add_cell_controllers(self, cell):
        """No row in the handlers' user data: a closure holding the row box makes a
        box -> cell -> controller -> closure -> box loop through C that Python's GC can't
        see, so every row ListView throws away would leak (~50MB per open). The handlers
        find their row from the widget instead (cell_at)."""
        click = Gtk.GestureClick(button=0)
        click.connect("released", self.on_cell_click)
        cell.add_controller(click)
        press = Gtk.GestureLongPress()
        press.connect("pressed", self.on_cell_long_press)
        cell.add_controller(press)
        hover = Gtk.EventControllerMotion()
        hover.connect("enter", self.on_cell_hover)
        cell.add_controller(hover)

    @staticmethod
    def cell_at(controller):
        """(row box, column) of the cell an event controller sits on (cell -> line -> box)."""
        cell = controller.get_widget()
        return cell.get_parent().get_parent(), cell.col

    def bind_row(self, _factory, li):
        box, row = li.get_child(), li.get_item()
        box.row = row
        self.bound[row.index] = box
        box.header.set_visible(row.header)
        for kind, (line, _) in box.lines.items():
            line.set_visible(kind == row.kind)
        if row.header:
            box.header.set_label(row.section)
            return
        for col, cell in enumerate(self.line_of(box, row.kind)[1]):
            has = col < len(row.cells)
            cell.set_opacity(1 if has else 0)
            if row.kind == "mix":
                cell.key = row.cells[col][1] if has else None
                cell.set_from_paintable(self.stickers.get(cell.key) if has else None)
                if has and cell.key not in self.stickers:
                    self.fetch_sticker(cell.key)
            else:
                cell.set_label(row.cells[col][1] if has else "")
        self.paint(row.index)

    def unbind_row(self, _factory, li):
        box = li.get_child()
        if self.bound.get(box.row.index) is box:
            del self.bound[box.row.index]

    def paint(self, row_index: int):
        """Mark the selected cell in one on-screen row."""
        box = self.bound.get(row_index)
        if box is None or box.row.header:
            return
        sel_row, sel_col = self.where[self.sel] if self.flat else (-1, -1)
        for col, cell in enumerate(self.line_of(box, box.row.kind)[1]):
            (cell.add_css_class if row_index == sel_row and col == sel_col else cell.remove_css_class)("sel")

    def frequent(self) -> list[Emoji]:
        now = time.time()
        ranked = sorted(((frecency(ts, now), b) for b, ts in self.state["uses"].items() if b in self.by_base),
                        reverse=True)
        return [self.by_base[b] for _, b in ranked[:FREQUENT_MAX]]

    def sections(self) -> list[tuple[str, list, str]]:
        """[(title, items, kind)] for the current tab and search."""
        q = self.query
        if self.tab == "kaomoji":
            if q:
                return [("Search Results", [k for k in self.kaomoji if all(t in k.hay for t in q)], "kao")]
            return [(s, [k for k in self.kaomoji if k.section == s], "kao")
                    for s in dict.fromkeys(k.section for k in self.kaomoji)]
        if self.tab == "kitchen":
            if self.kitchen is None:
                return []
            if self.kitchen_base is None:
                bases = [e for e in self.emoji if norm(e.base) in self.kitchen]
                if q:
                    scored = [(s, e.order, e) for e in bases if (s := score(e, q)) is not None]
                    bases = [e for *_, e in sorted(scored, key=lambda x: x[:2])]
                return [("Pick an Emoji to Mix", bases, "emoji")]
            base = self.kitchen_base
            pairs = (pair.split("=", 1) for pair in self.kitchen.get(norm(base.base), b"").decode().split())
            mixes = [Mix(base, self.by_norm[p], path) for p, path in pairs
                     if p in self.by_norm and (not q or score(self.by_norm[p], q) is not None)]
            mixes.sort(key=lambda m: m.partner.order)
            return [(f"{base.base}  + …", mixes, "mix")]
        if q:
            scored = [(s, e.order, e) for e in self.emoji if (s := score(e, q)) is not None]
            return [("Search Results", [e for *_, e in sorted(scored, key=lambda x: x[:2])], "emoji")]
        if self.tab == "frequent":
            return [(FREQUENT[2], self.frequent(), "emoji")]
        groups = [(title, [e for e in self.emoji if e.group == g], "emoji") for g, _, title in GROUPS
                  if self.tab in ("all", g)]
        return ([(FREQUENT[2], self.frequent(), "emoji")] if self.tab == "all" else []) + groups

    def glyph(self, e: Emoji) -> str:
        return e.glyph(self.state["tones"].get(e.base, 0))

    def refresh(self, keep: int = 0):
        self.close_strip()
        self.rows, self.flat, self.where, self.tops = [], [], [], [0]
        for title, items, kind in self.sections():
            if not items:
                continue
            self.rows.append(Row(len(self.rows), title, "header"))
            per = KAO_COLS if kind == "kao" else COLS
            for i in range(0, len(items), per):
                if kind == "emoji":
                    chunk = [(e, self.glyph(e)) for e in items[i:i + per]]
                elif kind == "kao":
                    chunk = [(k, k.text) for k in items[i:i + per]]
                else:
                    chunk = [(m, m.path) for m in items[i:i + per]]
                r = Row(len(self.rows), title, kind, start=len(self.flat), cells=chunk)
                self.where += [(r.index, c) for c in range(len(chunk))]
                self.flat += chunk
                self.rows.append(r)
        for r in self.rows:  # y of each line's top edge, for scrolling and the sticky header
            self.tops.append(self.tops[-1] + ROW_H[r.kind])
        self.sel = min(keep, max(0, len(self.flat) - 1))  # before splice: binding paints the selection
        self.bound.clear()
        self.glide.stop()  # (one in flight was headed for a line of the old list)
        # To the top *before* swapping the rows: ListView re-anchors to the item it was
        # scrolled to, so a scroll requested after a splice into a shorter list (e.g. from
        # far down the Kitchen's emoji list to one emoji's mashups) gets undone at layout.
        self.scroller.get_vadjustment().set_value(0)
        # in place, so row widgets are recycled (a new model rebuilds all of them, ~40ms)
        self.store.splice(0, self.store.get_n_items(), self.rows)

        local = self.tab in ("kaomoji", "kitchen")  # these search within themselves
        for key, b in self.tab_buttons.items():
            (b.add_css_class if key == self.tab and (local or not self.query) else b.remove_css_class)("active")
        if self.flat:
            self.body.set_visible_child_name("list")
            # back to the top; ListView.scroll_to also moves its scroll anchor (a plain
            # set_value(0) gets undone, as it restores the old anchor after a splice)
            self.listview.scroll_to(0, Gtk.ListScrollFlags.NONE, None)
            self.select(self.sel, animate=False)
        else:
            if self.load_error:
                msg = self.load_error
            elif self.tab == "kitchen" and self.kitchen is None:
                msg = self.kitchen_msg
            elif self.query:
                msg = "No matches"
            else:
                msg = "Nothing used yet"
            self.empty.set_label(msg)
            self.body.set_visible_child_name("empty")
            self.update_status()
        self.update_sticky()

    def on_scrolled(self, _adj):
        self.update_sticky()
        self.close_strip()
        self.flash_scrollbar()

    def flash_scrollbar(self):
        """Show the scroll indicator while scrolling; it fades out shortly after."""
        if not self.shown:
            return
        self.scrollbar.add_css_class("visible")
        if self.scrollbar_fade:
            GLib.source_remove(self.scrollbar_fade)

        def fade():
            self.scrollbar_fade = 0
            self.scrollbar.remove_css_class("visible")
            return GLib.SOURCE_REMOVE
        self.scrollbar_fade = GLib.timeout_add(900, fade)

    def update_sticky(self):
        """Show the section the top of the list is in, over the list (a sticky header),
        once the list has scrolled: at the top, the section's own header is right there."""
        value = self.scroller.get_vadjustment().get_value()
        self.sticky.set_visible(bool(self.rows) and value > 0.5)
        if not self.rows:
            return
        top = bisect.bisect_right(self.tops, value + 0.5) - 1
        self.sticky.set_label(self.rows[max(0, min(top, len(self.rows) - 1))].section)

    def update_status(self):
        """Bottom line: the selected emoji's name, or the set picked so far; plus a key hint."""
        cur = self.flat[self.sel][0] if self.flat else None
        self.sel_name.set_label(cur.name if cur else "")
        self.tray_label.set_label("".join(g for _, g in self.tray))
        self.sel_name.set_visible(not self.tray)
        self.tray_label.set_visible(bool(self.tray))
        if self.tray:
            hint = "↵ insert all   ⌫ undo"
        elif self.tab == "kitchen" and self.kitchen_base is None:
            hint = "↵ mix it"
        elif isinstance(cur, Mix):
            hint = "↵ paste sticker   ⌫ back"
        elif isinstance(cur, Emoji):
            mix = "kitchen" not in self.hidden_tabs and self.kitchen_has(cur)
            more = self.on_pick is None  # (one asked for is one: there's no picking several)
            hint = ("⌃T tone   " if cur.tones else "") + ("⌃K mix   " if mix else "") + ("⌃↵ more" if more else "↵ pick")
        else:
            hint = "⌃↵ pick more" if self.on_pick is None else ""
        self.hint.set_label(hint)

    # ── selection ─────────────────────────────────────────────────────
    def select(self, i: int, scroll: bool = True, animate: bool = True):
        if not self.flat:
            return
        old_row = self.where[self.sel][0]
        self.sel = max(0, min(len(self.flat) - 1, i))
        row, _ = self.where[self.sel]
        self.paint(old_row)
        self.paint(row)
        self.update_status()
        if scroll:
            self.scroll_into_view(row, animate)

    def scroll_into_view(self, row: int, animate: bool = True):
        """Minimal scroll that shows the line fully below the sticky header, gliding there
        (shared Glide). (ListView.scroll_to always snaps the line to the very top, under
        the header.)"""
        top, bottom = self.tops[row], self.tops[row + 1]
        if row == 1 and self.rows[0].header:
            top = 0  # first line: show its own header too, i.e. scroll all the way up
        self.glide.into_view(max(0, top - (HEADER if top else 0)), bottom, animate)

    def move_vertical(self, lines: int):
        """Same column, `lines` emoji rows up/down (headers skipped)."""
        if not self.flat:
            return
        row, col = self.where[self.sel]
        emoji_rows = [r for r in self.rows if not r.header]
        k = next(n for n, r in enumerate(emoji_rows) if r.index == row)
        target = emoji_rows[max(0, min(len(emoji_rows) - 1, k + lines))]
        self.select(target.start + min(col, len(target.cells) - 1))

    def on_cell_hover(self, ctl, _x, _y):
        box, col = self.cell_at(ctl)
        if self.strip_for is None and not box.row.header and col < len(box.row.cells):
            self.select(box.row.start + col, scroll=False)

    def on_cell_click(self, gesture, _n, _x, _y):
        box, col = self.cell_at(gesture)
        if self.long_pressed:  # this release ends a long press, which opened the tone strip
            self.long_pressed = False
            return
        if box.row.header or col >= len(box.row.cells):
            return
        self.select(box.row.start + col, scroll=False)
        if gesture.get_current_button() == 3 and box.row.kind == "emoji":
            self.open_strip()
            return
        state = gesture.get_current_event_state()
        self.choose(add=bool(state & Gdk.ModifierType.CONTROL_MASK),
                    copy=bool(state & Gdk.ModifierType.SHIFT_MASK))

    def on_cell_long_press(self, gesture, _x, _y):
        box, col = self.cell_at(gesture)
        if box.row.kind == "emoji" and col < len(box.row.cells) and box.row.cells[col][0].tones:
            self.long_pressed = True
            self.select(box.row.start + col, scroll=False)
            self.open_strip()

    # ── skin tone strip ───────────────────────────────────────────────
    def open_strip(self):
        """Variant picker over the selected emoji: plain + 5 skin tones."""
        if not self.flat:
            return
        emoji = self.flat[self.sel][0]
        row, col = self.where[self.sel]
        box = self.bound.get(row)
        if not isinstance(emoji, Emoji) or not emoji.tones or box is None or box.row.kind != "emoji":
            return
        for lab, g in zip(self.strip_cells, [emoji.base, *emoji.tones]):
            lab.set_label(g)
        ok, b = self.line_of(box, "emoji")[1][col].compute_bounds(self.overlay)
        if not ok:
            return
        width = 6 * CELL + 10
        x = b.origin.x + CELL / 2 - width / 2
        x = max(0, min(x, self.overlay.get_width() - width))
        y = b.origin.y - CELL - 14 if b.origin.y - CELL - 14 >= 0 else b.origin.y + CELL + 4
        self.strip.set_margin_start(int(x))
        self.strip.set_margin_top(int(y))
        self.strip_for = self.sel
        self.strip_select(self.state["tones"].get(emoji.base, 0))
        self.strip.set_visible(True)

    def close_strip(self):
        self.strip_for = None
        self.strip.set_visible(False)

    def strip_select(self, i: int):
        self.strip_pos = max(0, min(5, i))
        for n, lab in enumerate(self.strip_cells):
            (lab.add_css_class if n == self.strip_pos else lab.remove_css_class)("sel")

    def on_strip_click(self, gesture, _n, _x, _y, i):
        self.strip_select(i)
        state = gesture.get_current_event_state()
        self.pick_tone(add=bool(state & Gdk.ModifierType.CONTROL_MASK),
                       copy=bool(state & Gdk.ModifierType.SHIFT_MASK))

    def pick_tone(self, add=False, copy=False):
        """Remember the tone for this emoji (it shows that way from now on), then use it."""
        if self.strip_for is None:
            return
        emoji = self.flat[self.strip_for][0]
        if self.strip_pos:
            self.state["tones"][emoji.base] = self.strip_pos
        else:
            self.state["tones"].pop(emoji.base, None)
        save_state(self.state)
        keep, value = self.strip_for, self.scroller.get_vadjustment().get_value()
        self.refresh(keep=keep)  # redraw with the new tone
        GLib.idle_add(lambda: self.scroller.get_vadjustment().set_value(value) and False)
        self.choose(add=add, copy=copy)
