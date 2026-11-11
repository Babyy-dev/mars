"""Paints the dictation pill from the panel's state and springs: the bars (or the writing
ripple, or the check), the hands-free caption and stop mark, a message; and, on a layer
of its own behind the glass, the glow. Everything is GSK nodes (colors in rounded clips,
gradients, text), cheap enough to redraw every frame; the check alone is a little cairo,
for the half second it's drawn."""

import math

import cairo
from gi.repository import Gdk, Graphene, Gsk, Gtk, Pango

from mars_shell.shared.icons import SymbolicIcons
from mars_shell.shared.tokens import BODY, FONT_TEXT_NAME, SECONDARY_ALPHA

HEIGHT = 40           # the pill
PAD = 16              # inside its ends
BARS = 13
BAR_W, BAR_GAP = 3.0, 3.0
BARS_SPAN = BARS * BAR_W + (BARS - 1) * BAR_GAP
DOT = 3.0             # a bar at silence: a dot
BAR_MAX = 22.0
STOP = 24             # hands-free's stop mark: a circle this wide...
STOP_ROOM = STOP + 8  # ...and the room it adds
CAPTION_GAP = 10
ICON = 18
RIPPLE_S = 1.1        # one wave of the writing ripple
BREATH_S = 2.4        # silence breathing
HUE_DRIFT = 0.05      # laps/s of the colors along the bars
GLOW_BLUR = 18.0      # px: how far the light around the pill spreads
GLOW_REST = 0.3       # its strength in silence, of a full voice's


def clamp(x: float) -> float:
    return min(1.0, max(0.0, x))


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def rgba(color, alpha: float) -> Gdk.RGBA:
    return Gdk.RGBA(red=color[0], green=color[1], blue=color[2], alpha=clamp(alpha))


def rounded(x: float, y: float, w: float, h: float, radius: float) -> Gsk.RoundedRect:
    rect = Graphene.Rect()  # kept in names: a chained init's result points into a temporary
    rect.init(x, y, w, h)
    shape = Gsk.RoundedRect()
    shape.init_from_rect(rect, radius)
    return shape


class Pill(Gtk.Widget):
    """The glass (.glass.pill, drawn by GTK) and what's in it."""

    __gtype_name__ = "MarsShellDictatePill"

    def __init__(self, panel):
        super().__init__(css_classes=["glass", "pill"])
        self.panel = panel
        self.colors = {name: (1.0, 1.0, 1.0) for name in ("fg", "accent", "purple", "teal", "red", "accent_dim")}
        self.icons = SymbolicIcons(self)
        self.font = Pango.FontDescription.from_string(f"{FONT_TEXT_NAME} Semi-Bold")
        self.font.set_absolute_size(BODY * Pango.SCALE)
        self.layouts = {}  # text -> layout

    def warm_up(self) -> None:
        self.layout("Hands-free").get_pixel_extents()

    def recolor(self, colors: dict) -> None:
        self.colors = {name: (c.red, c.green, c.blue) for name, c in colors.items()}
        self.icons.clear()

    def layout(self, text: str) -> Pango.Layout:
        layout = self.layouts.get(text)
        if layout is None:
            if len(self.layouts) > 16:
                self.layouts.clear()
            layout = self.layouts[text] = self.create_pango_layout(text)
            layout.set_font_description(self.font)
        return layout

    def text_width(self, text: str) -> float:
        return self.layout(text).get_pixel_size()[0]

    def message_width(self, text: str) -> float:
        return PAD + ICON + 9 + self.text_width(text) + PAD + 4

    def hue(self, i: int, t: float):
        """The bars' colors: accent, purple and teal around a loop that drifts along them."""
        stops = (self.colors["accent"], self.colors["purple"], self.colors["teal"])
        x = (i / (BARS - 1) * 0.8 + t * HUE_DRIFT) % 1.0 * 3
        k = int(x)
        return mix(stops[k], stops[(k + 1) % 3], x - k)

    # ── painting ──

    def do_snapshot(self, snap: Gtk.Snapshot) -> None:
        p, w, h = self.panel, self.get_width(), self.get_height()
        if p.mode is None:
            return
        snap.push_rounded_clip(rounded(0, 0, w, h, h / 2))  # the ends of things stay inside
        t = p.clock()
        bars = clamp(p.bars.value)
        if bars > 0.01:
            self.paint_bars(snap, p, w, h, t, bars)
        if p.stop.value > 0.01:
            self.paint_stop(snap, w, h, clamp(p.stop.value))
        if p.caption.value > 0.01:
            layout = self.layout("Hands-free")
            tw, th = layout.get_pixel_size()
            self.paint_text(snap, layout, PAD + 2, (h - th) / 2, rgba(self.colors["fg"], SECONDARY_ALPHA * clamp(p.caption.value)))
        if p.check.value > 0.01:
            self.paint_check(snap, w, h, p.check.value)
        if p.message and p.text.value > 0.01:
            self.paint_message(snap, p.message, h, clamp(p.text.value))
        snap.pop()

    def bars_centre(self, p, w: float) -> float:
        """Where the bars sit: the middle, or between the caption and the stop mark."""
        left = PAD + clamp(p.caption.value) * (p.caption_w + CAPTION_GAP)
        right = w - clamp(p.stop.value) * STOP_ROOM - PAD
        return (left + right) / 2 if p.stop.value > 0.01 else w / 2

    def paint_bars(self, snap, p, w, h, t, alpha) -> None:
        fg = self.colors["fg"]
        x = self.bars_centre(p, w) - BARS_SPAN / 2
        mid = (BARS - 1) / 2
        work = clamp(p.work.value)
        armed = clamp(p.armed.value)
        for i in range(BARS):
            d = abs(i - mid)
            # listening: the level, flowing outward, a little weaker toward the ends, each
            # bar with its own slow wobble so they never move in lockstep
            v = p.voice_at(d * 0.045)
            weight = 0.5 + 0.5 * math.exp(-(d / 3.4) ** 2)
            wobble = 1 + 0.16 * math.sin(t * (5.1 + 0.83 * i) + i * 1.7)
            level = clamp(v * weight * wobble)
            # writing: a ripple running along them
            wave = max(0.0, math.sin(t * 2 * math.pi / RIPPLE_S - i * 0.55)) ** 2
            height = DOT + (BAR_MAX - DOT) * level
            height += (DOT + 6.0 * wave - height) * work
            breath = 0.5 + 0.18 * math.sin(t * 2 * math.pi / BREATH_S - i * 0.4)
            a = breath + (1.0 - breath) * clamp(level * 2.5)
            a += (0.45 + 0.55 * wave - a) * work
            a *= (1 - 0.6 * armed) * alpha
            tint = 0.2 + 0.8 * clamp(level * 2.2)
            tint += (wave - tint) * work
            color = mix(fg, self.hue(i, t), tint * (1 - armed))
            bx = x + i * (BAR_W + BAR_GAP)
            snap.push_rounded_clip(rounded(bx, (h - height) / 2, BAR_W, height, BAR_W / 2))
            rect = Graphene.Rect()
            rect.init(bx, (h - height) / 2, BAR_W, height)
            snap.append_color(rgba(color, a), rect)
            snap.pop()

    def paint_stop(self, snap, w, h, s) -> None:
        fg = self.colors["fg"]
        cx, cy = w - PAD + 4 - STOP / 2, h / 2
        r = STOP / 2 * (0.6 + 0.4 * s)
        snap.push_rounded_clip(rounded(cx - r, cy - r, 2 * r, 2 * r, r))
        rect = Graphene.Rect()
        rect.init(cx - r, cy - r, 2 * r, 2 * r)
        snap.append_color(rgba(fg, 0.12 * s), rect)
        snap.pop()
        q = 4.5 * s
        snap.push_rounded_clip(rounded(cx - q, cy - q, 2 * q, 2 * q, 2.0))
        mark = Graphene.Rect()
        mark.init(cx - q, cy - q, 2 * q, 2 * q)
        snap.append_color(rgba(fg, 0.9 * s), mark)
        snap.pop()

    def paint_check(self, snap, w, h, t) -> None:
        """A check drawn t (0..1, overshooting a little) of the way along its stroke."""
        box = Graphene.Rect()
        box.init(0, 0, w, h)
        cr = snap.append_cairo(box)
        cx, cy = w / 2, h / 2
        points = ((cx - 6.5, cy + 0.5), (cx - 2.0, cy + 5.0), (cx + 7.0, cy - 5.0))
        lengths = [math.dist(points[0], points[1]), math.dist(points[1], points[2])]
        left = min(1.0, max(0.0, t)) * sum(lengths)
        cr.set_source_rgba(*self.colors["fg"], min(1.0, t * 3))
        cr.set_line_width(2.4)
        cr.set_line_cap(cairo.LINE_CAP_ROUND)
        cr.set_line_join(cairo.LINE_JOIN_ROUND)
        cr.move_to(*points[0])
        for (a, b), length in zip(zip(points, points[1:]), lengths):
            if left <= 0:
                break
            f = min(1.0, left / length)
            cr.line_to(a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f)
            left -= length
        cr.stroke()

    def paint_message(self, snap, message, h, alpha) -> None:
        icon, text, role = message
        color = self.colors.get(role, self.colors["fg"])
        self.icons.draw(snap, icon, PAD, (h - ICON) / 2, ICON, color, alpha)
        layout = self.layout(text)
        _, th = layout.get_pixel_size()
        self.paint_text(snap, layout, PAD + ICON + 9, (h - th) / 2, rgba(self.colors["fg"], 0.9 * alpha))

    def paint_text(self, snap, layout, x, y, color) -> None:
        snap.save()
        point = Graphene.Point()
        point.init(x, y)
        snap.translate(point)
        snap.append_layout(layout, color)
        snap.restore()


class Aura(Gtk.Widget):
    """The glow behind the glass: colored light hugging the pill's edge (blurred outset
    shadows: GSK draws those analytically, no blur pass), three hues drifting slowly
    around it, swelling with the voice."""

    __gtype_name__ = "MarsShellDictateAura"

    def __init__(self, panel):
        super().__init__()
        self.panel = panel

    def do_snapshot(self, snap: Gtk.Snapshot) -> None:
        p = self.panel
        if p.mode is None:
            return
        colors = p.pill.colors
        t = p.clock()
        voice = clamp(p.aura.value)
        strength = clamp(p.glow.value) * (GLOW_REST + (1 - GLOW_REST) * voice)
        if p.mode == "working":  # breathing with the ripple
            strength = clamp(p.glow.value) * (0.45 + 0.2 * math.sin(t * 2 * math.pi / RIPPLE_S))
        elif p.mode == "done":
            strength = voice * (1 - 0.7 * clamp(p.check.value))
        if strength < 0.01:
            return
        pill_w = max(HEIGHT, p.width.value)
        x0 = (self.get_width() - pill_w) / 2 + p.shake.value
        y0 = p.pill.get_margin_top()
        shape = rounded(x0, y0, pill_w, HEIGHT, HEIGHT / 2)
        for color, dx, drift, speed, phase in ((colors["accent"], -0.30, 10, 0.9, 0.0),
                                               (colors["purple"], 0.30, 12, 0.7, 2.1),
                                               (colors["teal"], 0.0, 16, 1.3, 4.2)):
            x = dx * pill_w * 0.5 + drift * math.sin(t * speed + phase)
            y = 2.0 * math.sin(t * speed * 0.8 + phase)
            snap.append_outset_shadow(shape, rgba(color, 0.75 * strength), x, y,
                                      1.0 + 5.0 * voice, GLOW_BLUR)
