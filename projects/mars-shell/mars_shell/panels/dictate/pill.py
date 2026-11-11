"""Paints the dictation pill from the panel's state and springs: the bars (or the writing
ripple, or the check), the words so far, the hands-free caption and stop mark, a message;
and, on a layer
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
TEXT_GAP = 12         # between the bars and the words
TEXT_FADE = 28        # px over which words sliding off the left fade out
EDGE_FADE = 14        # ...and the newest, still coming in on the right
GLOW_BLUR = 18.0      # px: how far the light around the pill spreads
GLOW_REST = 0.2       # its strength in silence, of a full voice's
GLOW_ALPHA = 0.55     # its strongest
CHIP_H = 26           # a message's action (Undo): a chip at the pill's end...
CHIP_INSET = 7        # ...this far in from it (corners nest: 20 - 7 = 13, the chip's radius)
CHIP_PAD = 11
CHIP_GAP = 12         # between the message and its chip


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
        self.words = self.create_pango_layout("")  # the words so far: one line
        self.words.set_font_description(self.font)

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

    def set_words(self, text: str) -> float:
        """The words to show; returns their full width."""
        self.words.set_text(" ".join(text.split()), -1)
        return self.words.get_pixel_size()[0]

    def message_width(self, message) -> float:
        width = PAD + ICON + 9 + self.text_width(message[1])
        if len(message) > 3:  # an action at the end
            return width + CHIP_GAP + self.chip_width(message[3]) + CHIP_INSET
        return width + PAD + 4

    def chip_width(self, text: str) -> float:
        return self.text_width(text) + 2 * CHIP_PAD

    def chip(self, message, w: float, h: float):
        """(x, y, width, height) of a message's action chip, or None."""
        if len(message) < 4:
            return None
        cw = self.chip_width(message[3])
        return w - CHIP_INSET - cw, (h - CHIP_H) / 2, cw, CHIP_H

    def hue(self, x: float):
        """The bars' color at x (0..1 along them): accent through teal to purple, so a bar
        changes color as it scrolls by."""
        stops = (self.colors["accent"], self.colors["teal"], self.colors["purple"])
        x = clamp(x) * 2
        k = min(1, int(x))
        return mix(stops[k], stops[k + 1], x - k)

    # ── painting ──

    def do_snapshot(self, snap: Gtk.Snapshot) -> None:
        p, w, h = self.panel, self.get_width(), self.get_height()
        if p.mode is None:
            return
        snap.push_rounded_clip(rounded(0, 0, w, h, h / 2))  # the ends of things stay inside
        t = p.clock()
        bars = clamp(p.bars.value)
        bars_x, text_x, text_w = self.places(p, w)
        if bars > 0.01:
            self.paint_bars(snap, p, bars_x, h, t, bars)
        if text_w > 1 and p.words:
            self.paint_words(snap, p, text_x, text_w, h, bars)
        if p.stop.value > 0.01:
            self.paint_stop(snap, w, h, clamp(p.stop.value))
        if p.caption.value > 0.01:
            layout = self.layout("Hands-free")
            tw, th = layout.get_pixel_size()
            self.paint_text(snap, layout, PAD + 2, (h - th) / 2, rgba(self.colors["fg"], SECONDARY_ALPHA * clamp(p.caption.value)))
        if p.check.value > 0.01:
            self.paint_check(snap, w, h, p.check.value)
        if p.message and p.text.value > 0.01:
            self.paint_message(snap, p.message, w, h, clamp(p.text.value))
        snap.pop()

    def places(self, p, w: float) -> tuple[float, float, float]:
        """Where the bars start, where the words start, and how wide the words show: the
        bars and words together in the middle of what the caption and stop mark leave."""
        left = PAD + clamp(p.caption.value) * (p.caption_w + CAPTION_GAP)
        right = w - clamp(p.stop.value) * STOP_ROOM - PAD
        words = max(0.0, p.text_w.value)
        content = BARS_SPAN + min(1.0, words / TEXT_GAP) * TEXT_GAP + words
        bars_x = left + max(0.0, (right - left - content) / 2)
        return bars_x, bars_x + BARS_SPAN + TEXT_GAP, min(words, max(0.0, right - bars_x - BARS_SPAN - TEXT_GAP))

    def paint_bars(self, snap, p, x0, h, t, alpha) -> None:
        """The voice scrolling by: each bar is one slot (panel.SLOT) of it, the newest on the
        right, still growing while it's being said; silence is dots, breathing."""
        fg = self.colors["fg"]
        pitch = BAR_W + BAR_GAP
        right = x0 + BARS_SPAN - BAR_W
        work = clamp(p.work.value)
        armed = clamp(p.armed.value)
        breath = 0.5 + 0.14 * math.sin(t * 2 * math.pi / BREATH_S)
        for back in range(BARS + 1):
            level, slid = p.bar(back)
            bx = right - (back + slid) * pitch
            edge = clamp((bx - x0) / pitch + 1)  # the oldest fades out as it leaves
            if edge <= 0:
                continue
            # writing: a ripple running along them, left to right
            i = (bx - x0) / pitch
            wave = max(0.0, math.sin(t * 2 * math.pi / RIPPLE_S - i * 0.55)) ** 2
            height = DOT + (BAR_MAX - DOT) * level
            height += (DOT + 6.0 * wave - height) * work
            a = breath + (1.0 - breath) * clamp(level * 2.5)
            a += (0.45 + 0.55 * wave - a) * work
            a *= (1 - 0.6 * armed) * alpha * edge
            tint = 0.15 + 0.7 * clamp(level * 2.0)
            tint += (wave - tint) * work
            color = mix(fg, self.hue((bx - x0) / BARS_SPAN), tint * (1 - armed))
            snap.push_rounded_clip(rounded(bx, (h - height) / 2, BAR_W, height, BAR_W / 2))
            rect = Graphene.Rect()
            rect.init(bx, (h - height) / 2, BAR_W, height)
            snap.append_color(rgba(color, a), rect)
            snap.pop()

    def paint_words(self, snap, p, x, width, h, alpha) -> None:
        """The words so far, from x, width px of them showing: the newest at the right
        end, the older ones sliding off the left, fading as they go."""
        area = Graphene.Rect()
        area.init(x, 0, width, h)
        snap.push_clip(area)
        slid = max(0.0, p.text_x.value)
        full, th = self.words.get_pixel_size()
        # soft edges: the left one as older words slide off, the right one while the newest
        # is still coming into view (the line catching up with it)
        left = 1 - clamp(slid / TEXT_FADE)
        right = 1 - clamp((full - slid - width) / EDGE_FADE)
        fading = left < 1 or right < 1
        if fading:
            snap.push_mask(Gsk.MaskMode.ALPHA)
            start, end = Graphene.Point(), Graphene.Point()
            start.init(x, 0)
            end.init(x + width, 0)
            stops = []
            for at, a in ((0.0, left), (min(0.45, TEXT_FADE / width), 1.0),
                          (max(0.55, 1 - EDGE_FADE / width), 1.0), (1.0, right)):
                stop = Gsk.ColorStop()
                stop.offset = at
                stop.color = Gdk.RGBA(red=0, green=0, blue=0, alpha=a)
                stops.append(stop)
            snap.append_linear_gradient(area, start, end, stops)
            snap.pop()
        self.paint_text(snap, self.words, x - slid, (h - th) / 2, rgba(self.colors["fg"], 0.92 * alpha))
        if fading:
            snap.pop()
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

    def paint_message(self, snap, message, w, h, alpha) -> None:
        icon, text, role = message[:3]
        color = self.colors.get(role, self.colors["fg"])
        self.icons.draw(snap, icon, PAD, (h - ICON) / 2, ICON, color, alpha)
        layout = self.layout(text)
        _, th = layout.get_pixel_size()
        self.paint_text(snap, layout, PAD + ICON + 9, (h - th) / 2, rgba(self.colors["fg"], 0.9 * alpha))
        if chip := self.chip(message, w, h):
            x, y, cw, ch = chip
            accent = self.colors["accent"]
            snap.push_rounded_clip(rounded(x, y, cw, ch, ch / 2))
            bounds = Graphene.Rect()
            bounds.init(x, y, cw, ch)
            snap.append_color(rgba(accent, (0.16 + 0.1 * clamp(self.panel.hover.value)) * alpha), bounds)
            snap.pop()
            layout = self.layout(message[3])
            _, th = layout.get_pixel_size()
            self.paint_text(snap, layout, x + CHIP_PAD, (h - th) / 2, rgba(accent, alpha))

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
        # each hue a few px off centre, wandering a little: the same light all round the
        # pill whatever its width (offsets scaled by the width pushed it past the ends)
        for color, dx, drift, speed, phase in ((colors["accent"], -5, 4, 0.9, 0.0),
                                               (colors["purple"], 5, 4, 0.7, 2.1),
                                               (colors["teal"], 0, 5, 1.3, 4.2)):
            x = dx + drift * math.sin(t * speed + phase)
            y = 2.0 * math.sin(t * speed * 0.8 + phase)
            snap.append_outset_shadow(shape, rgba(color, GLOW_ALPHA * strength), x, y,
                                      1.0 + 5.0 * voice, GLOW_BLUR)
