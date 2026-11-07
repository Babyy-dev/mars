"""The frozen screen: draw a loop (or drag a box) to select, or select words in text mode.

Everything is drawn with GSK render nodes (GPU), so the full-resolution freeze,
the dimming, the stroke and the edge glow stay smooth at 60fps.
"""

import math
from collections.abc import Callable

from gi.repository import Gdk, Graphene, Gsk, Gtk

from .ocr import Word
from .theme import alpha

PAD = 8           # added around a drawn loop
MIN_SIZE = 16     # smaller than this is a tap, not a selection
RADIUS = 18       # selection corner radius
HANDLE_R = 5      # word selection end handles (drag them to resize)
HANDLE_GAP = 3


def rect(x, y, w, h) -> Graphene.Rect:
    return Graphene.Rect().init(x, y, w, h)


def rounded_rect(x, y, w, h, r) -> Gsk.RoundedRect:
    rr = Gsk.RoundedRect()
    rr.init_from_rect(rect(x, y, w, h), min(r, w / 2, h / 2))
    return rr


def approach(current: float, target: float, dt: float, speed: float) -> float:
    """Frame-rate independent ease toward target."""
    return target + (current - target) * math.exp(-dt * speed)


def stop(offset: float, color: Gdk.RGBA) -> Gsk.ColorStop:
    s = Gsk.ColorStop()
    s.offset, s.color = offset, color
    return s


class LensCanvas(Gtk.Widget):
    __gtype_name__ = "MarsLensCanvas"

    def __init__(self, texture: Gdk.Texture, colors: dict[str, Gdk.RGBA],
                 on_region: Callable, on_words: Callable, on_clear: Callable):
        super().__init__(hexpand=True, vexpand=True, focusable=True)
        self.texture = texture
        self.c = colors
        self.on_region, self.on_words, self.on_clear = on_region, on_words, on_clear

        self.mode = "circle"
        self.words: list[Word] = []         # whole-screen OCR, logical coords, reading order
        self.region_words: list[Word] = []  # OCR of the circled region, logical coords
        self.code_boxes: list[tuple[float, float, float, float]] = []  # QR codes on screen (x, y, w, h)
        self.points: list[tuple[float, float]] = []
        self.drag_start = (0.0, 0.0)
        self.dragging = False
        self.gesture: str | None = None     # what the current drag does: circle | text | none
        # Word selection, as indices into self.words: the anchor stays put, the focus
        # end moves (dragging, Shift+arrows). Both None when no words are selected.
        self.anchor_i: int | None = None
        self.focus_i: int | None = None

        self.sel: tuple[float, float, float, float] | None = None
        self.sel_shown: list[float] | None = None
        self.busy = 0

        # animated values
        self.intro = 0.0      # base dim fade-in
        self.sel_dim = 0.0    # extra dim outside the selection
        self.stroke_a = 0.0
        self.glow = 0.0
        self.words_a = 0.0    # word highlight fade (text mode)
        self.spin = 0.0
        self.last_t: int | None = None

        drag = Gtk.GestureDrag(button=Gdk.BUTTON_PRIMARY)
        drag.connect("drag-begin", self.on_drag_begin)
        drag.connect("drag-update", self.on_drag_update)
        drag.connect("drag-end", self.on_drag_end)
        self.add_controller(drag)
        self.set_cursor_from_name("crosshair")
        self.add_tick_callback(self.on_tick)

    # ---- state ------------------------------------------------------------

    def set_mode(self, mode: str):
        self.mode = mode
        self.set_cursor_from_name("text" if mode == "text" else "crosshair")
        self.queue_draw()

    def set_words(self, words: list[Word]):
        self.words = words
        self.queue_draw()

    def set_region_words(self, words: list[Word]):
        self.region_words = words
        self.queue_draw()

    def set_code_boxes(self, boxes):
        self.code_boxes = boxes
        self.queue_draw()

    def set_busy(self, busy: bool):
        self.busy = max(0, self.busy + (1 if busy else -1))

    def clear(self):
        self.sel = None
        self.anchor_i = self.focus_i = None
        self.region_words = []
        self.points = []
        self.queue_draw()

    def pick(self, anchor: int, focus: int | None = None):
        """Select words anchor..focus (either order) and report them."""
        self.sel = None
        self.anchor_i, self.focus_i = anchor, anchor if focus is None else focus
        self.queue_draw()
        self.on_words(self.picked_words)

    def select_all_words(self):
        if self.words:
            self.pick(0, len(self.words) - 1)

    @property
    def picked(self) -> tuple[int, int] | None:
        if self.anchor_i is None:
            return None
        return min(self.anchor_i, self.focus_i), max(self.anchor_i, self.focus_i)

    @property
    def picked_words(self) -> list[Word]:
        return self.words[self.picked[0]:self.picked[1] + 1] if self.picked else []

    # ---- keyboard ---------------------------------------------------------

    def move(self, key: str, extend: bool) -> bool:
        """Arrows move the selection by a word / line; with Shift they move only its focus end."""
        if not self.words:
            return False
        if self.focus_i is None:
            self.pick(0)
            return True
        i, last = self.focus_i, len(self.words) - 1
        line = self.words[i].line
        if key == "left":
            j = max(i - 1, 0)
        elif key == "right":
            j = min(i + 1, last)
        elif key == "up":
            j = self.row_neighbor(i, -1)
        elif key == "down":
            j = self.row_neighbor(i, 1)
        elif key == "home":
            j = next(k for k, w in enumerate(self.words) if w.line == line)
        elif key == "end":
            j = max(k for k, w in enumerate(self.words) if w.line == line)
        else:
            return False
        if extend:
            self.pick(self.anchor_i, j)
        else:
            self.pick(j)
        return True

    def row_neighbor(self, i: int, direction: int) -> int:
        """Word on the next row above/below word i: in the same text block if there is
        one (so it doesn't jump into a side panel), else the one most directly below."""
        cur = self.words[i]
        cx, cy = cur.x + cur.w / 2, cur.y + cur.h / 2
        ahead = [(k, w) for k, w in enumerate(self.words)
                 if (w.y + w.h / 2 - cy) * direction > cur.h * 0.5]
        if not ahead:
            return i
        same_block = [(k, w) for k, w in ahead if w.line[0] == cur.line[0]]
        if same_block:
            gap = min(abs(w.y + w.h / 2 - cy) for _, w in same_block)
            row = [(k, w) for k, w in same_block if abs(w.y + w.h / 2 - cy) - gap < cur.h * 0.6]
            return min(row, key=lambda kw: abs(kw[1].x + kw[1].w / 2 - cx))[0]

        def cost(w):  # vertical gap, plus horizontal distance (0 if it overlaps our column)
            dx = max(w.x - cx, 0, cx - (w.x + w.w))
            return abs(w.y + w.h / 2 - cy) + 3 * dx
        return min(ahead, key=lambda kw: cost(kw[1]))[0]

    # ---- pointer ----------------------------------------------------------

    def word_at(self, x: float, y: float, slack: float | None = 4) -> int | None:
        """Index of the word under (x, y); with slack=None, the nearest one."""
        best, best_d = None, math.inf
        for i, w in enumerate(self.words):
            dx = max(w.x - x, 0, x - (w.x + w.w))
            dy = max(w.y - y, 0, y - (w.y + w.h))
            d = math.hypot(dx, dy * 3)  # vertical distance counts more: stay on the line
            if d < best_d:
                best, best_d = i, d
        return best if slack is None or best_d <= slack else None

    def handles(self) -> list[tuple[int, float, float]]:
        """(word index, x, y) of the start and end handles of the word selection."""
        if not self.picked:
            return []
        lo, hi = self.words[self.picked[0]], self.words[self.picked[1]]
        return [(self.picked[0], lo.x - HANDLE_GAP, lo.y + lo.h + HANDLE_GAP + HANDLE_R),
                (self.picked[1], hi.x + hi.w + HANDLE_GAP, hi.y + hi.h + HANDLE_GAP + HANDLE_R)]

    def handle_at(self, x: float, y: float) -> int | None:
        for i, hx, hy in self.handles():
            if math.hypot(x - hx, y - hy) <= HANDLE_R + 10:
                return i
        return None

    def on_drag_begin(self, gesture, x, y):
        self.grab_focus()
        self.dragging = True
        self.drag_start = (x, y)
        self.points = [(x, y)]
        shift = bool(gesture.get_current_event_state() & Gdk.ModifierType.SHIFT_MASK)
        handle = self.handle_at(x, y)
        on_word = self.word_at(x, y, slack=6)

        if handle is not None:
            # Grabbed an end handle: the other end stays.
            lo, hi = self.picked
            self.gesture = "text"
            self.anchor_i, self.focus_i = (hi, lo) if handle == lo else (lo, hi)
        elif self.mode == "text" or (self.picked and on_word is not None):
            # Text mode, or pressing on text while words are selected: this drag selects text.
            i = on_word if on_word is not None else self.word_at(x, y, slack=40)
            self.gesture = "text" if i is not None else "none"
            if i is None:
                pass
            elif shift and self.picked:
                self.focus_i = i
            elif self.picked and self.picked[0] <= i <= self.picked[1] and self.picked[0] != self.picked[1]:
                # Pressed inside a multi-word selection: drag its nearer end.
                lo, hi = self.picked
                self.anchor_i, self.focus_i = (lo, hi) if hi - i <= i - lo else (hi, lo)
            else:
                self.sel = None
                self.anchor_i = self.focus_i = i
        else:
            self.gesture = "circle"
            self.stroke_a = 1.0
        self.queue_draw()

    def on_drag_update(self, _gesture, dx, dy):
        x, y = self.drag_start[0] + dx, self.drag_start[1] + dy
        if self.gesture == "text":
            if math.hypot(dx, dy) >= 4:  # don't let press jitter move the focus
                self.focus_i = self.word_at(x, y, slack=None)
        elif self.gesture == "circle":
            px, py = self.points[-1]
            if math.hypot(x - px, y - py) >= 2:
                self.points.append((x, y))
            self.stroke_a = 1.0
        self.queue_draw()

    def on_drag_end(self, _gesture, dx, dy):
        self.dragging = False
        gesture, self.gesture = self.gesture, None
        if gesture == "text":
            self.on_words(self.picked_words)
            return
        if gesture == "none":  # text mode, pressed far from any text
            if math.hypot(dx, dy) < 4 and (self.sel or self.picked):
                self.clear()
                self.on_clear()
            return
        xs, ys = [p[0] for p in self.points], [p[1] for p in self.points]
        x0, y0 = max(min(xs) - PAD, 0), max(min(ys) - PAD, 0)
        x1, y1 = min(max(xs) + PAD, self.get_width()), min(max(ys) + PAD, self.get_height())
        if (x1 - x0) - 2 * PAD < MIN_SIZE and (y1 - y0) - 2 * PAD < MIN_SIZE:
            self.tap(*self.points[-1])
            return
        self.select_region(x0, y0, x1 - x0, y1 - y0)

    def tap(self, x, y):
        """Tap a word to pick it (like the phone); tap elsewhere to start over."""
        self.points = []
        i = self.word_at(x, y)
        if i is not None:
            self.pick(i)
        elif self.sel or self.picked:
            self.clear()
            self.on_clear()

    def select_region(self, x, y, w, h):
        if self.sel_shown is None or self.sel is None:
            self.sel_shown = [x, y, w, h]  # first selection appears in place, later ones glide
        self.sel = (x, y, w, h)
        self.anchor_i = self.focus_i = None
        self.region_words = []
        self.on_region(x, y, w, h)
        self.queue_draw()

    # ---- animation --------------------------------------------------------

    def on_tick(self, _widget, clock):
        t = clock.get_frame_time()
        dt = 0 if self.last_t is None else min((t - self.last_t) / 1e6, 0.1)
        self.last_t = t
        before = (self.intro, self.sel_dim, self.stroke_a, self.glow, self.words_a, self.sel_shown and tuple(self.sel_shown))

        self.intro = approach(self.intro, 1.0, dt, 14)
        self.sel_dim = approach(self.sel_dim, 1.0 if (self.sel or self.picked) else 0.0, dt, 14)
        if not self.dragging:
            self.stroke_a = approach(self.stroke_a, 0.0, dt, 9)
        # Glow while waiting for you to pick something, and while working on it.
        glow_on = self.busy > 0 or not (self.sel or self.picked)
        self.glow = approach(self.glow, 1.0 if glow_on else 0.0, dt, 6 if glow_on else 3)
        self.words_a = approach(self.words_a, 1.0 if self.mode == "text" and self.words else 0.0, dt, 12)
        self.spin = (self.spin + dt * 120) % 360
        if self.sel and self.sel_shown:
            self.sel_shown = [approach(a, b, dt, 16) for a, b in zip(self.sel_shown, self.sel)]

        after = (self.intro, self.sel_dim, self.stroke_a, self.glow, self.words_a, self.sel_shown and tuple(self.sel_shown))
        moving = any(abs(a - b) > 1e-3 for a, b in zip(_flat(before), _flat(after)))
        if moving or self.glow > 0.005:
            self.queue_draw()
        return True

    # ---- drawing ----------------------------------------------------------

    def do_snapshot(self, s: Gtk.Snapshot):
        w, h = self.get_width(), self.get_height()
        full = rect(0, 0, w, h)
        s.append_scaled_texture(self.texture, Gsk.ScalingFilter.NEAREST, full)

        bg, fg = self.c["bg"], self.c["fg"]
        base = 0.22 * self.intro
        if self.sel_shown and self.sel_dim > 0.002 and not self.picked:
            x, y, sw, sh = self.sel_shown
            hole = rounded_rect(x, y, sw, sh, RADIUS)
            b = Gsk.PathBuilder.new()
            b.add_rect(full)
            b.add_rounded_rect(hole)
            s.append_fill(b.to_path(), Gsk.FillRule.EVEN_ODD, alpha(bg, base + 0.38 * self.sel_dim))
            inner = Gsk.PathBuilder.new()
            inner.add_rounded_rect(hole)
            s.append_fill(inner.to_path(), Gsk.FillRule.WINDING, alpha(bg, base * (1 - self.sel_dim)))
            self.draw_words(s, self.region_words, alpha(fg, 0.10 * self.sel_dim))
            self.draw_brackets(s, x, y, sw, sh, self.sel_dim)
        else:
            s.append_color(alpha(bg, base + (0.25 * self.sel_dim if self.picked else 0)), full)

        if self.code_boxes and not (self.sel or self.picked):
            for x, y, bw, bh in self.code_boxes:
                self.draw_brackets(s, x - 6, y - 6, bw + 12, bh + 12, self.intro)
        if self.words_a > 0.002:
            self.draw_words(s, self.words, alpha(fg, 0.12 * self.words_a))
        if self.picked:
            self.draw_lines(s, self.picked_words, alpha(self.c["accent"], 0.38))
            self.draw_handles(s)
        if self.stroke_a > 0.002 and len(self.points) > 1:
            self.draw_stroke(s, self.stroke_a)
        if self.glow > 0.005:
            self.draw_edge_glow(s, w, h, self.glow)

    @staticmethod
    def draw_words(s, words, color, pad=2):
        if not words:
            return
        b = Gsk.PathBuilder.new()
        for wd in words:
            b.add_rounded_rect(rounded_rect(wd.x - pad, wd.y - pad, wd.w + 2 * pad, wd.h + 2 * pad, 4))
        s.append_fill(b.to_path(), Gsk.FillRule.WINDING, color)

    @staticmethod
    def draw_lines(s, words, color, pad=3):
        """One highlight per line of the picked words, like a text selection."""
        spans: dict[tuple, list[float]] = {}
        for wd in words:
            box = spans.setdefault(wd.line, [wd.x, wd.y, wd.x + wd.w, wd.y + wd.h])
            box[0], box[1] = min(box[0], wd.x), min(box[1], wd.y)
            box[2], box[3] = max(box[2], wd.x + wd.w), max(box[3], wd.y + wd.h)
        b = Gsk.PathBuilder.new()
        for x0, y0, x1, y1 in spans.values():
            b.add_rounded_rect(rounded_rect(x0 - pad, y0 - pad, x1 - x0 + 2 * pad, y1 - y0 + 2 * pad, 5))
        s.append_fill(b.to_path(), Gsk.FillRule.WINDING, color)

    def draw_handles(self, s):
        """Phone-style handles: a bar along each end of the selection with a knob below it."""
        color = self.c["accent"]
        b = Gsk.PathBuilder.new()
        for i, hx, hy in self.handles():
            w = self.words[i]
            b.add_rect(rect(hx - 1, w.y - HANDLE_GAP, 2, w.h + 2 * HANDLE_GAP))
            b.add_circle(Graphene.Point().init(hx, hy), HANDLE_R)
        s.append_fill(b.to_path(), Gsk.FillRule.WINDING, color)

    def draw_brackets(self, s, x, y, w, h, a):
        r = min(RADIUS, w / 2, h / 2)
        L = max(r, min(40, w / 2.5, h / 2.5))
        b = Gsk.PathBuilder.new()
        b.move_to(x, y + L); b.line_to(x, y + r); b.arc_to(x, y, x + r, y); b.line_to(x + L, y)
        b.move_to(x + w - L, y); b.line_to(x + w - r, y); b.arc_to(x + w, y, x + w, y + r); b.line_to(x + w, y + L)
        b.move_to(x + w, y + h - L); b.line_to(x + w, y + h - r); b.arc_to(x + w, y + h, x + w - r, y + h); b.line_to(x + w - L, y + h)
        b.move_to(x + L, y + h); b.line_to(x + r, y + h); b.arc_to(x, y + h, x, y + h - r); b.line_to(x, y + h - L)
        path = b.to_path()
        outline = Gsk.PathBuilder.new()
        outline.add_rounded_rect(rounded_rect(x, y, w, h, RADIUS))
        s.append_stroke(outline.to_path(), Gsk.Stroke.new(1), alpha(self.c["fg"], 0.35 * a))
        stroke = Gsk.Stroke.new(4)
        stroke.set_line_cap(Gsk.LineCap.ROUND)
        s.push_blur(6)
        s.append_stroke(path, stroke, alpha(self.c["fg"], 0.8 * a))
        s.pop()
        s.append_stroke(path, stroke, alpha(self.c["fg"], a))

    def draw_stroke(self, s, a):
        pts = self.points
        b = Gsk.PathBuilder.new()
        b.move_to(*pts[0])
        for (x0, y0), (x1, y1) in zip(pts[1:-1], pts[2:]):
            b.quad_to(x0, y0, (x0 + x1) / 2, (y0 + y1) / 2)  # midpoint smoothing
        b.line_to(*pts[-1])
        path = b.to_path()
        stroke = Gsk.Stroke.new(5)
        stroke.set_line_cap(Gsk.LineCap.ROUND)
        stroke.set_line_join(Gsk.LineJoin.ROUND)
        glow = Gsk.Stroke.new(10)
        glow.set_line_cap(Gsk.LineCap.ROUND)
        glow.set_line_join(Gsk.LineJoin.ROUND)
        s.push_blur(8)
        s.append_stroke(path, glow, alpha(self.c["border_glow"], a))
        s.pop()
        s.append_stroke(path, stroke, alpha(self.c["fg"], a))

    def draw_edge_glow(self, s, w, h, a):
        """Two comets (fg -> window-border glow color) circling the screen edge."""
        fg, glow = self.c["fg"], self.c["border_glow"]
        clear = alpha(fg, 0)
        stops = []
        for base in (0.0, 0.5):
            stops += [stop(base, clear), stop(base + 0.12, alpha(glow, a)), stop(base + 0.24, alpha(fg, a)), stop(base + 0.36, clear)]
        stops.append(stop(1.0, clear))
        b = Gsk.PathBuilder.new()
        b.add_rect(rect(0, 0, w, h))
        path = b.to_path()
        full = rect(0, 0, w, h)
        center = Graphene.Point().init(w / 2, h / 2)
        s.push_blur(18)
        s.push_stroke(path, Gsk.Stroke.new(24))
        s.append_conic_gradient(full, center, self.spin, stops)
        s.pop()
        s.pop()
        s.push_stroke(path, Gsk.Stroke.new(6))
        s.append_conic_gradient(full, center, self.spin, stops)
        s.pop()


def _flat(values):
    for v in values:
        if isinstance(v, tuple):
            yield from v
        elif v is None:
            yield 0.0
        else:
            yield v
