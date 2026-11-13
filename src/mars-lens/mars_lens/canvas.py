"""The frozen screen. Modeled on the phone's circle to search (recorded frame by frame):

  open       the screen shrinks into a rounded card; a soft color wash fades in, strongest at
             the bottom, drifting slowly until you select something
  circle     a tapered stroke: thick soft bright head, thin colored tail
  release    the stroke vanishes and the selection grows out from its center (slight overshoot);
             outside goes dark, inside stays crisp, a color aura glows behind the box, white brackets
  text       dim lifts, selected lines get a highlight with teardrop handles

Everything is drawn with GSK render nodes (GPU). Selections and words are kept in "doc"
coordinates (logical pixels of the frozen shot); the view transform (card scale + pan) maps
them to the widget.
"""

import math
import time
from collections.abc import Callable

from gi.repository import Gdk, Graphene, Gsk, Gtk, Pango
from mars_shell.shared.tokens import FONT_TEXT_NAME

from .ocr import Word
from .theme import alpha

PAD = 8            # added around a drawn loop
MIN_SIZE = 16      # smaller than this is a tap, not a selection
RADIUS = 16        # selection corner radius
CARD_SCALE = 0.965  # the frozen screen as a card
CARD_RADIUS = 26
OPEN_S = 0.42      # card + wash intro
REVEAL_S = 0.32    # selection grow-out
HANDLE = 7         # teardrop handle radius


def rect(x, y, w, h) -> Graphene.Rect:
    return Graphene.Rect().init(x, y, w, h)


def rounded_rect(x, y, w, h, r) -> Gsk.RoundedRect:
    rr = Gsk.RoundedRect()
    rr.init_from_rect(rect(x, y, w, h), max(0, min(r, w / 2, h / 2)))
    return rr


def point(x, y) -> Graphene.Point:
    return Graphene.Point().init(x, y)


def approach(current: float, target: float, dt: float, speed: float) -> float:
    """Frame-rate independent ease toward target."""
    return target + (current - target) * math.exp(-dt * speed)


def ease_out_cubic(t: float) -> float:
    return 1 - (1 - t) ** 3


def ease_out_back(t: float, s: float = 1.4) -> float:
    t -= 1
    return t * t * ((s + 1) * t + s) + 1


def mix(a: Gdk.RGBA, b: Gdk.RGBA, t: float) -> Gdk.RGBA:
    out = Gdk.RGBA()
    out.red, out.green, out.blue = (a.red + (b.red - a.red) * t, a.green + (b.green - a.green) * t,
                                    a.blue + (b.blue - a.blue) * t)
    out.alpha = a.alpha + (b.alpha - a.alpha) * t
    return out


def stop(offset: float, color: Gdk.RGBA) -> Gsk.ColorStop:
    s = Gsk.ColorStop()
    s.offset, s.color = offset, color
    return s


def smooth_path(pts) -> Gsk.Path:
    b = Gsk.PathBuilder.new()
    b.move_to(*pts[0])
    for (x0, y0), (x1, y1) in zip(pts[1:-1], pts[2:]):
        b.quad_to(x0, y0, (x0 + x1) / 2, (y0 + y1) / 2)  # midpoint smoothing
    b.line_to(*pts[-1])
    return b.to_path()


def _rounded_path(x, y, w, h, r) -> Gsk.Path:
    b = Gsk.PathBuilder.new()
    b.add_rounded_rect(rounded_rect(x, y, w, h, r))
    return b.to_path()


def round_stroke(width: float) -> Gsk.Stroke:
    st = Gsk.Stroke.new(width)
    st.set_line_cap(Gsk.LineCap.ROUND)
    st.set_line_join(Gsk.LineJoin.ROUND)
    return st


class LensCanvas(Gtk.Widget):
    __gtype_name__ = "MarsLensCanvas"

    def __init__(self, texture: Gdk.Texture, colors: dict[str, Gdk.RGBA],
                 on_region: Callable, on_words: Callable, on_clear: Callable, on_view: Callable,
                 find_section: Callable | None = None):
        super().__init__(hexpand=True, vexpand=True, focusable=True)
        self.texture = texture
        self.c = colors
        self.on_region, self.on_words, self.on_clear, self.on_view = on_region, on_words, on_clear, on_view
        self.find_section = find_section
        self.translations: list[tuple] = []  # in-place translation: (x, y, w, h, layout, bg, fg)
        self.tr_a = 0.0
        black = Gdk.RGBA()
        black.parse("#000000")
        self.black = black
        self.backdrop = mix(colors["bg"], black, 0.6)

        self.mode = "circle"
        self.words: list[Word] = []         # whole-screen OCR, doc coords, reading order
        self.code_boxes: list[tuple[float, float, float, float]] = []  # QR codes (x, y, w, h)
        self.points: list[tuple[float, float]] = []  # the stroke, doc coords
        self.drag_start = (0.0, 0.0)
        self.dragging = False
        self.gesture: str | None = None     # what the current drag does: circle | text | none
        # Word selection, as indices into self.words: the anchor stays put, the focus
        # end moves (dragging, Shift+arrows). Both None when no words are selected.
        self.anchor_i: int | None = None
        self.focus_i: int | None = None

        self.sel: tuple[float, float, float, float] | None = None  # box selection (x, y, w, h)
        self.sel_from = (0.0, 0.0, 0.0, 0.0)
        self.sel_t0 = 0.0
        self.sel_shown: tuple[float, float, float, float] | None = None
        self.busy = 0

        # animated values
        self.t_open = time.monotonic()
        self.open = 0.0
        self.wash = 0.0
        self.box_a = 0.0
        self.text_a = 0.0
        self.stroke_a = 0.0
        self.pan = 0.0
        self.pan_target = 0.0
        self.spin = 0.0
        self.last_t: int | None = None
        self.last_view = None

        drag = Gtk.GestureDrag(button=Gdk.BUTTON_PRIMARY)
        drag.connect("drag-begin", self.on_drag_begin)
        drag.connect("drag-update", self.on_drag_update)
        drag.connect("drag-end", self.on_drag_end)
        self.add_controller(drag)
        self.set_cursor_from_name("crosshair")
        self.add_tick_callback(self.on_tick)

    # ---- view transform ---------------------------------------------------

    def view(self) -> tuple[float, float, float]:
        """(k, ox, oy): widget = doc * k + offset."""
        w, h = self.get_width(), self.get_height()
        k = 1 - (1 - CARD_SCALE) * self.open
        return k, w * (1 - k) / 2, h * (1 - k) / 2 + self.pan

    def to_doc(self, x: float, y: float) -> tuple[float, float]:
        k, ox, oy = self.view()
        return (x - ox) / k, (y - oy) / k

    def to_view_box(self, box) -> tuple[float, float, float, float]:
        """Doc (x, y, w, h) -> widget (x0, y0, x1, y1)."""
        k, ox, oy = self.view()
        x, y, w, h = box
        return x * k + ox, y * k + oy, (x + w) * k + ox, (y + h) * k + oy

    def set_pan(self, pan: float):
        self.pan_target = pan

    # ---- state ------------------------------------------------------------

    def set_mode(self, mode: str):
        self.mode = mode
        self.set_cursor_from_name("text" if mode == "text" else "crosshair")
        self.queue_draw()

    def set_words(self, words: list[Word]):
        self.words = words
        self.queue_draw()

    def set_code_boxes(self, boxes):
        self.code_boxes = boxes
        self.queue_draw()

    def set_translations(self, items):
        """items: [(x, y, w, h, text, bg RGBA, fg RGBA, font_px)] in doc coords. Each is laid out
        to fit its paragraph box, shrinking the font if the translation runs longer."""
        out = []
        for x, y, w, h, text, bg, fg, font_px in items:
            layout = self.create_pango_layout(text)
            layout.set_width(int(w * Pango.SCALE))
            layout.set_wrap(Pango.WrapMode.WORD_CHAR)
            size = font_px
            while True:
                desc = Pango.FontDescription.from_string(FONT_TEXT_NAME)
                desc.set_absolute_size(size * Pango.SCALE)
                layout.set_font_description(desc)
                if layout.get_pixel_size()[1] <= h * 1.1 or size <= 7:
                    break
                size -= 0.5
            out.append((x, y, w, h, layout, bg, fg))
        self.translations = out
        self.queue_draw()

    def set_busy(self, busy: bool):
        self.busy = max(0, self.busy + (1 if busy else -1))

    def clear(self):
        self.sel = None
        self.anchor_i = self.focus_i = None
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

    def words_in(self, box) -> list[int]:
        x, y, w, h = box
        return [i for i, wd in enumerate(self.words)
                if x <= wd.x + wd.w / 2 <= x + w and y <= wd.y + wd.h / 2 <= y + h]

    def select_text_in_box(self) -> bool:
        """The box selection's "Select text": pick the words inside it."""
        inside = self.words_in(self.sel) if self.sel else []
        if inside:
            self.pick(inside[0], inside[-1])
        return bool(inside)

    @property
    def picked(self) -> tuple[int, int] | None:
        if self.anchor_i is None:
            return None
        return min(self.anchor_i, self.focus_i), max(self.anchor_i, self.focus_i)

    @property
    def picked_words(self) -> list[Word]:
        return self.words[self.picked[0]:self.picked[1] + 1] if self.picked else []

    def picked_box(self) -> tuple[float, float, float, float] | None:
        ws = self.picked_words
        if not ws:
            return None
        x0, y0 = min(w.x for w in ws), min(w.y for w in ws)
        return x0, y0, max(w.x + w.w for w in ws) - x0, max(w.y + w.h for w in ws) - y0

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

    # ---- pointer (all positions converted to doc coords first) ------------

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

    def handles(self) -> list[tuple[int, float, float, bool]]:
        """(word index, center x, center y, is_start) of the teardrop handles."""
        if not self.picked:
            return []
        lo, hi = self.words[self.picked[0]], self.words[self.picked[1]]
        return [(self.picked[0], lo.x - HANDLE, lo.y + lo.h + HANDLE, True),
                (self.picked[1], hi.x + hi.w + HANDLE, hi.y + hi.h + HANDLE, False)]

    def handle_at(self, x: float, y: float) -> int | None:
        for i, hx, hy, _start in self.handles():
            if math.hypot(x - hx, y - hy) <= HANDLE + 10:
                return i
        return None

    def on_drag_begin(self, gesture, wx, wy):
        self.grab_focus()
        self.dragging = True
        x, y = self.to_doc(wx, wy)
        self.drag_start = (wx, wy)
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
        x, y = self.to_doc(self.drag_start[0] + dx, self.drag_start[1] + dy)
        if self.gesture == "text":
            if math.hypot(dx, dy) >= 4:  # don't let press jitter move the focus
                self.focus_i = self.word_at(x, y, slack=None)
        elif self.gesture == "circle":
            px, py = self.points[-1]
            if math.hypot(x - px, y - py) >= 3:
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
        w, h = self.get_width(), self.get_height()
        x0, y0 = max(min(xs) - PAD, 0), max(min(ys) - PAD, 0)
        x1, y1 = min(max(xs) + PAD, w), min(max(ys) + PAD, h)
        if (x1 - x0) - 2 * PAD < MIN_SIZE and (y1 - y0) - 2 * PAD < MIN_SIZE:
            self.tap(*self.points[-1])
            return
        self.stroke_a = min(self.stroke_a, 0.6)  # the phone drops the stroke right away
        self.select_region(x0, y0, x1 - x0, y1 - y0)

    def tap(self, x, y):
        """Like the phone: tap a word to pick it, tap a paragraph / card / image to select that
        section, tap empty background to start over."""
        self.points = []
        i = self.word_at(x, y)
        box = None if i is not None or not self.find_section else self.find_section(x, y)
        if i is not None:
            self.pick(i)
        elif box:
            self.select_region(*box)
        elif self.sel or self.picked:
            self.clear()
            self.on_clear()

    def select_region(self, x, y, w, h):
        if self.sel and self.sel_shown:
            self.sel_from = self.sel_shown  # re-circle: glide from the old box
        else:  # grow out from the middle of the new one
            self.sel_from = (x + w * 0.35, y + h * 0.35, w * 0.3, h * 0.3)
        self.sel_t0 = time.monotonic()
        self.sel = (x, y, w, h)
        self.sel_shown = self.sel_from
        self.anchor_i = self.focus_i = None
        self.on_region(x, y, w, h)
        self.queue_draw()

    # ---- animation --------------------------------------------------------

    def on_tick(self, _widget, clock):
        t = clock.get_frame_time()
        first = self.last_t is None
        dt = 0 if first else min((t - self.last_t) / 1e6, 0.1)
        self.last_t = t
        now = time.monotonic()

        if first:
            self.t_open = now  # the intro starts on the first frame, not at construction
        self.open = ease_out_cubic(min((now - self.t_open) / OPEN_S, 1))
        nothing = not (self.sel or self.picked)
        self.wash = approach(self.wash, 1.0 if nothing else 0.0, dt, 10 if nothing else 14)
        self.box_a = approach(self.box_a, 1.0 if self.sel else 0.0, dt, 16)
        self.text_a = approach(self.text_a, 1.0 if self.picked else 0.0, dt, 16)
        self.tr_a = approach(self.tr_a, 1.0 if self.translations else 0.0, dt, 12)
        if not self.dragging:
            self.stroke_a = approach(self.stroke_a, 0.0, dt, 18)
        self.pan = approach(self.pan, self.pan_target, dt, 12)
        self.spin = (self.spin + dt * (140 if self.busy else 0)) % 360
        if self.sel:
            p = min((now - self.sel_t0) / REVEAL_S, 1)
            e = ease_out_back(p)
            self.sel_shown = tuple(a + (b - a) * e for a, b in zip(self.sel_from, self.sel))

        self.queue_draw()  # the wash drifts and the aura spins, so there's always motion
        view = (self.view(), self.sel_shown, self.picked)
        if view != self.last_view:
            self.last_view = view
            self.on_view()
        return True

    # ---- drawing ----------------------------------------------------------

    def do_snapshot(self, s: Gtk.Snapshot):
        w, h = self.get_width(), self.get_height()
        full = rect(0, 0, w, h)
        s.append_color(self.backdrop, full)

        k, ox, oy = self.view()
        s.save()
        s.translate(point(ox, oy))
        s.scale(k, k)
        s.push_rounded_clip(rounded_rect(0, 0, w, h, CARD_RADIUS * self.open / k))
        scaling = Gsk.ScalingFilter.NEAREST if k == 1 else Gsk.ScalingFilter.LINEAR
        s.append_scaled_texture(self.texture, scaling, full)
        if self.translations and self.tr_a > 0.002:
            self.draw_translations(s, self.tr_a)

        if self.text_a > 0.002:
            s.append_color(alpha(self.black, 0.22 * self.text_a), full)
        if self.box_a > 0.002 and self.sel_shown:
            self.draw_box_selection(s, w, h, scaling)
        if not self.sel and not self.picked:
            for x, y, bw, bh in self.code_boxes:
                self.draw_brackets(s, x - 6, y - 6, bw + 12, bh + 12, self.open)
        if self.picked:
            self.draw_lines(s, self.picked_words, alpha(self.c["accent_alt"], 0.45 * self.text_a))
            self.draw_handles(s)
        s.pop()
        if self.stroke_a > 0.002 and len(self.points) > 1:
            self.draw_stroke(s, self.stroke_a)
        s.restore()

        if self.wash > 0.002:
            self.draw_wash(s, w, h, self.wash * self.open)

    def draw_translations(self, s, a):
        """Translated text painted over each paragraph, in that paragraph's own colors."""
        for x, y, w, h, layout, bg, fg in self.translations:
            s.append_fill(_rounded_path(x - 3, y - 3, w + 6, h + 6, 4), Gsk.FillRule.WINDING, alpha(bg, a))
            lh = layout.get_pixel_size()[1]
            s.save()
            s.translate(point(x, y + max(0, (h - lh) / 2)))
            s.append_layout(layout, alpha(fg, a))
            s.restore()

    def draw_wash(self, s, w, h, a):
        """Soft color blobs (the phone's glow), slowly drifting. Nord aurora/frost colors."""
        c = self.c
        t = time.monotonic()
        blobs = [  # cx, cy (fractions), rx, ry (fractions of w, h), color, strength
            (0.50, 1.10, 0.80, 0.55, c["green"], 0.50),
            (0.06, 0.98, 0.45, 0.45, c["teal"], 0.45),
            (0.00, 0.10, 0.48, 0.50, c["accent_dim"], 0.50),
            (1.00, 0.00, 0.48, 0.45, c["red"], 0.45),
            (0.70, -0.05, 0.30, 0.30, c["purple"], 0.30),
            (1.02, 0.60, 0.25, 0.35, c["yellow"], 0.22),
        ]
        for i, (cx, cy, rx, ry, color, strength) in enumerate(blobs):
            cx += 0.025 * math.sin(t * 0.45 + i * 1.7)
            cy += 0.025 * math.cos(t * 0.38 + i * 2.3)
            stops = [stop(0, alpha(color, strength * a)), stop(0.5, alpha(color, strength * 0.45 * a)),
                     stop(1, alpha(color, 0))]
            s.append_radial_gradient(rect(0, 0, w, h), point(cx * w, cy * h), rx * w, ry * h, 0, 1, stops)

    def draw_box_selection(self, s, w, h, scaling):
        a = self.box_a
        x, y, bw, bh = self.sel_shown
        bw, bh = max(bw, 1), max(bh, 1)
        hole = rounded_rect(x, y, bw, bh, RADIUS)
        # outside goes dark
        b = Gsk.PathBuilder.new()
        b.add_rect(rect(0, 0, w, h))
        b.add_rounded_rect(hole)
        s.append_fill(b.to_path(), Gsk.FillRule.EVEN_ODD, alpha(self.black, 0.62 * a))
        # aura: a blurred ring of color around the box
        c = self.c
        ring = Gsk.PathBuilder.new()
        ring.add_rounded_rect(rounded_rect(x - 4, y - 4, bw + 8, bh + 8, RADIUS + 4))
        colors = [(0.0, c["red"]), (0.12, c["orange"]), (0.25, c["yellow"]), (0.42, c["green"]),
                  (0.58, c["teal"]), (0.75, c["accent_dim"]), (0.9, c["purple"]), (1.0, c["red"])]
        stops = [stop(o, alpha(col, 0.95 * a)) for o, col in colors]
        bounds = rect(x - 80, y - 80, bw + 160, bh + 160)
        s.push_blur(26)
        s.push_stroke(ring.to_path(), Gsk.Stroke.new(30))
        s.append_conic_gradient(bounds, point(x + bw / 2, y + bh / 2), self.spin, stops)
        s.pop()
        s.pop()
        # inside stays crisp: redraw the shot over the aura's inner bleed
        s.push_rounded_clip(hole)
        s.append_scaled_texture(self.texture, scaling, rect(0, 0, w, h))
        s.pop()
        self.draw_brackets(s, x, y, bw, bh, a)

    @staticmethod
    def draw_lines(s, words, color, pad=3):
        """One highlight per run of words on a line, like a text selection. A big horizontal gap
        (tesseract sometimes puts two columns on one line) starts a new run."""
        spans: list[list[float]] = []
        prev = None
        for wd in words:
            box = spans[-1] if spans else None
            gap = wd.x - box[2] if box else 0
            if prev is None or wd.line != prev.line or gap > 2.5 * max(wd.h, prev.h) or gap < -wd.h:
                spans.append([wd.x, wd.y, wd.x + wd.w, wd.y + wd.h])
            else:
                box[1], box[2], box[3] = min(box[1], wd.y), max(box[2], wd.x + wd.w), max(box[3], wd.y + wd.h)
            prev = wd
        b = Gsk.PathBuilder.new()
        for x0, y0, x1, y1 in spans:
            b.add_rounded_rect(rounded_rect(x0 - pad, y0 - pad, x1 - x0 + 2 * pad, y1 - y0 + 2 * pad, 4))
        s.append_fill(b.to_path(), Gsk.FillRule.WINDING, color)

    def draw_handles(self, s):
        """Android-style teardrops: a circle with the corner that touches the text squared off."""
        r = HANDLE
        round_, square = Graphene.Size().init(r, r), Graphene.Size().init(0, 0)
        b = Gsk.PathBuilder.new()
        for _i, hx, hy, is_start in self.handles():
            rr = Gsk.RoundedRect()
            bounds = rect(hx - r, hy - r, 2 * r, 2 * r)
            if is_start:  # point up-right, at the start of the first word
                rr.init(bounds, round_, square, round_, round_)
            else:         # point up-left, at the end of the last word
                rr.init(bounds, square, round_, round_, round_)
            b.add_rounded_rect(rr)
        s.append_fill(b.to_path(), Gsk.FillRule.WINDING, alpha(self.c["accent_alt"], self.text_a))

    def draw_brackets(self, s, x, y, w, h, a):
        r = min(RADIUS, w / 2, h / 2)
        L = max(r, min(34, w / 2.5, h / 2.5))
        b = Gsk.PathBuilder.new()
        b.move_to(x, y + L); b.line_to(x, y + r); b.arc_to(x, y, x + r, y); b.line_to(x + L, y)
        b.move_to(x + w - L, y); b.line_to(x + w - r, y); b.arc_to(x + w, y, x + w, y + r); b.line_to(x + w, y + L)
        b.move_to(x + w, y + h - L); b.line_to(x + w, y + h - r); b.arc_to(x + w, y + h, x + w - r, y + h); b.line_to(x + w - L, y + h)
        b.move_to(x + L, y + h); b.line_to(x + r, y + h); b.arc_to(x, y + h, x, y + h - r); b.line_to(x, y + h - L)
        s.append_stroke(b.to_path(), round_stroke(4.5), alpha(self.c["fg_bright"], a))

    def draw_stroke(self, s, a):
        """Tapered: the tail is thin and colored, the head (latest points) thick, bright and soft."""
        pts = self.points
        n = len(pts)
        c = self.c
        s.push_blur(10)
        s.append_stroke(smooth_path(pts), round_stroke(12), alpha(c["accent"], 0.75 * a))
        head = pts[-max(3, n // 4):]
        if len(head) > 1:
            s.append_stroke(smooth_path(head), round_stroke(30), alpha(c["fg_bright"], 0.6 * a))
        s.pop()
        tail_c, head_c = c["accent"], c["fg_bright"]
        for i in range(1, n):
            t = i / (n - 1)
            b = Gsk.PathBuilder.new()
            b.move_to(*pts[i - 1])
            b.line_to(*pts[i])
            s.append_stroke(b.to_path(), round_stroke(5 + 11 * t ** 1.6), alpha(mix(tail_c, head_c, t ** 2), a))
