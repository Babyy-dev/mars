"""How the lock screen's Now Bar looks: its layout, the cover's colours, and each frame
painted with cairo. LockPaint is LockCanvas's drawing half (lock.py has the rest).

Shut, it's a pill tinted from the cover: the cover in a circle, the title over the
controls, the wave along its bottom edge. Open, it's the card: the cover large with the
title on it, a seek bar you can drag with the wave on its played part, bigger controls;
between the cover and the seek bar, as on the phone, a row with where it's playing and a
lyrics button. Flipped, the cover shows the lyrics, gliding line to line.
"""

import math
from pathlib import Path

from gi.repository import GLib

from mars_shell.shared.tokens import FONT_MONO_NAME, FONT_TEXT_NAME

from .common import ICON_LYRICS, clip, fmt_time, log
from .lockdraw import (blurred, cover_surface, draw_control, draw_hills, ease, lerp,
                       mean_colour, rounded, scaled, text_surface)
from .players import PLAYING, identity

PILL = (576, 150)
ART = 86           # the pill's cover circle
CARD = 520         # the card's cover
CHARS = 30         # of title (and artist) that fit beside the pill's cover
TINT = 80          # the pill's brightest channel at its top...
TINT_FALL = 0.42   # ...and how much of that is left at its bottom
LYRICS_DIM = 0.55  # black over the flipped card's blurred cover


def face(size: int, mono: bool = False, bold: bool = False) -> str:
    return f"{FONT_MONO_NAME if mono else FONT_TEXT_NAME}{' Bold' if bold else ''} {size}px"


def cover_look(art: Path | None) -> dict:
    """What the cover gives: its surfaces and colours. Blocking (a worker thread: a
    decode, a blur and a scale are tens of ms, too long for the bar's loop)."""
    import cairo
    look = {}
    try:
        cover = cover_surface(art, CARD) if art else None
    except (OSError, ValueError) as e:
        log(f"lock screen art: {e}")
        cover = None
    if cover is None:  # no cover: a plain dark square
        cover = cairo.ImageSurface(cairo.FORMAT_RGB24, CARD, CARD)
        c = cairo.Context(cover)
        c.set_source_rgb(0.18, 0.18, 0.2)
        c.paint()
    mean = mean_colour(cover)
    top = [c * TINT / 255 / max(max(mean), 1e-3) for c in mean] if max(mean) > 0.03 else [0.19] * 3
    bright = [c / max(max(mean), 1e-3) for c in mean] if max(mean) > 0.03 else [0.8] * 3
    look["cover"] = cover
    look["pill"] = scaled(cover, ART)  # the shut pill's: at rest it's painted every wave frame
    look["tint"] = (top, [c * TINT_FALL for c in top])
    # the wave in the cover's colour, lightened, in three shades as the panel's
    look["wave"] = [tuple(lerp(c, 1.0, k) for c in bright) for k in (0.25, 0.45, 0.65)]
    backdrop = cairo.ImageSurface(cairo.FORMAT_RGB24, CARD, CARD)
    c = cairo.Context(backdrop)
    c.set_source_surface(blurred(cover))
    c.paint()
    c.set_source_rgba(0, 0, 0, LYRICS_DIM)
    c.paint()
    look["lyrics_bg"] = backdrop
    return look


class LockPaint:
    """Needs, from LockCanvas: size, open/flip/scroll springs, info, names, status,
    player, levels, look (cover_look's), lyrics, lines, now_line, drag, position()."""

    # ── layout (the canvas's pixels; it sits at the bottom centre of the screen) ──

    def layout(self) -> dict:
        w, h = self.size
        cx = w / 2
        pw, ph = PILL
        pill = (cx - pw / 2, h - 56 - ph, pw, ph)
        art = (pill[0] + 32, pill[1] + (ph - ART) / 2, ART, ART)
        card = (cx - CARD / 2, h - 330 - CARD, CARD, CARD)
        seek = (card[0], h - 184 - 76, CARD, 76)
        row = card[1] + CARD + 34  # between the cover and the seek bar: source, lyrics button
        return {
            "pill": pill, "art": art, "card": card, "seek": seek,
            "row": row, "lyrics": (card[0] + CARD - 22, row),
            "title": (cx + 45, pill[1] + 26),  # centre x, top
            # control: (pill centre, card centre)
            "previous": ((cx - 77, pill[1] + 98), (cx - 150, h - 56 - 60)),
            "play": ((cx + 45, pill[1] + 98), (cx, h - 56 - 60)),
            "next": ((cx + 166, pill[1] + 98), (cx + 150, h - 56 - 60)),
        }


    # ── text, drawn once per track ──

    def text(self, key: str, make):
        if key not in self.texts:
            self.texts[key] = make()
        return self.texts[key]

    def line(self, lines: list[str], i: int):
        """Lyric line i, laid out for the flipped card."""
        esc = GLib.markup_escape_text
        return self.text(f"line{i}", lambda: text_surface(f"<b>{esc(lines[i] or '♪')}</b>", face(28),
                                                          CARD - 72, wrap=True))


    # ── a frame ──

    def paint(self, cr):
        import cairo
        L = self.layout()
        t = self.open.value                 # 0 the pill .. 1 the card (a little past, springing)
        u = min(1.0, max(0.0, t))
        f = min(1.0, max(0.0, self.flip.value))
        w, h = self.size
        esc = GLib.markup_escape_text
        title, sub = self.names
        playing = self.status == PLAYING
        length = self.info["length"]
        pos = self.drag * length if self.drag is not None else self.position()

        # the pill, growing into the card's cover as it opens
        px, py, pw, ph = L["pill"]
        cx_, cy_, cw, ch = L["card"]
        box = (lerp(px, cx_, t), lerp(py, cy_, t), lerp(pw, cw, t), lerp(ph, ch, t))
        radius = lerp(ph / 2, 44, u)
        pill_alpha = 1 - ease(0.35, 0.95, t)
        if pill_alpha > 0:
            top, bottom = self.look["tint"]
            grad = cairo.LinearGradient(0, box[1], 0, box[1] + box[3])
            grad.add_color_stop_rgb(0, *top)
            grad.add_color_stop_rgb(1, *bottom)
            rounded(cr, *box, radius)
            cr.save()
            cr.clip()
            cr.set_source(grad)
            cr.paint_with_alpha(pill_alpha)
            # the wave along the pill's bottom edge, as on the phone
            draw_hills(cr, box[0] + radius * 0.6, box[0] + box[2] - radius * 0.6, box[1] + box[3] + 2,
                       32, self.levels, self.look["wave"], pill_alpha * (1 - u))
            cr.restore()

        # the cover: a circle in the pill, the card's big square when open
        ax, ay, aw, ah = L["art"]
        art = (lerp(ax, cx_, t), lerp(ay, cy_, t), lerp(aw, cw, t), lerp(ah, ch, t))
        cover = self.look["pill"] if t == 0 else self.look["cover"]
        cr.save()
        rounded(cr, *art, lerp(aw / 2, 44, u))
        cr.clip()
        cr.translate(art[0], art[1])
        cr.scale(art[2] / cover.get_width(), art[3] / cover.get_height())
        cr.set_source_surface(cover)
        cr.get_source().set_filter(cairo.FILTER_GOOD)
        cr.paint()
        cr.restore()
        if u > 0.01:
            cr.save()
            rounded(cr, *art, lerp(aw / 2, 44, u))
            cr.clip()
            # its foot darkened under the title...
            shade = cairo.LinearGradient(0, art[1] + art[3] * 0.5, 0, art[1] + art[3])
            shade.add_color_stop_rgba(0, 0, 0, 0, 0)
            shade.add_color_stop_rgba(1, 0, 0, 0, 0.6 * u)
            cr.set_source(shade)
            cr.paint()
            card_text = ease(0.6, 1.0, t) * (1 - f)
            if card_text > 0:
                pad = 28
                y = art[1] + art[3] - pad
                for key, markup, font in ((("sub", f'<span alpha="75%">{esc(sub)}</span>', face(17)) if sub
                                           else (None, None, None)),
                                          ("ctitle", f"<b>{esc(title)}</b>", face(26))):
                    if not key:
                        continue
                    surf = self.text(key, lambda m=markup, fo=font: text_surface(m, fo, CARD - 2 * pad, "center"))
                    y -= surf.get_height()
                    cr.set_source_surface(surf, art[0] + pad, y)
                    cr.paint_with_alpha(card_text)
                    y -= 4
            # ...and flipped: the lyrics over its blurred self
            if f > 0:
                cr.translate(art[0], art[1])
                cr.scale(art[2] / CARD, art[3] / CARD)
                cr.set_source_surface(self.look["lyrics_bg"])
                cr.paint_with_alpha(f)
                self.paint_lyrics(cr, f)
            cr.restore()

        # the pill's title, fading as it opens
        title_alpha = 1 - ease(0.0, 0.3, t)
        if title_alpha > 0:
            who = sub.split(" · ")[0]
            name = clip(title, CHARS)
            markup = f'<span weight="600">{esc(name)}</span>'
            room = CHARS - len(name) - 3
            if who and room >= 6:
                markup += f'<span alpha="60%"> · {esc(clip(who, room))}</span>'
            surf = self.text("ptitle", lambda: text_surface(markup, face(18), 420, "center"))
            tx, ty = L["title"]
            cr.set_source_surface(surf, tx - surf.get_width() / 2, ty + (t * 20))
            cr.paint_with_alpha(title_alpha)

        # under the cover, as on the phone: where it's playing, and the lyrics button
        seek_alpha = ease(0.55, 1.0, t)
        if seek_alpha > 0 and self.player:
            src = self.text("source", lambda: text_surface(f'<span alpha="60%">{esc(identity(self.player))}</span>',
                                                           face(16), 300))
            cr.set_source_surface(src, L["card"][0], L["row"] - src.get_height() / 2)
            cr.paint_with_alpha(seek_alpha)
            bx, by = L["lyrics"]
            found = not (self.lyrics and not self.lyrics[0])  # dim only once a lookup came back empty
            if f > 0.01:  # on: a tile behind it, as the panel's toggle
                rounded(cr, bx - 24, by - 22, 48, 44, 13)
                cr.set_source_rgba(1, 1, 1, 0.22 * seek_alpha * f)
                cr.fill()
            glyph = self.text("lyrics-glyph", lambda: text_surface(ICON_LYRICS, face(30, mono=True), 44, "center"))
            cr.set_source_surface(glyph, bx - 22, by - glyph.get_height() / 2)
            cr.paint_with_alpha(seek_alpha * (lerp(0.7, 1.0, f) if found else 0.3))

        # the seek bar, under the card
        if seek_alpha > 0:
            sx, sy, sw, sh = L["seek"]
            line_y = sy + 14
            at = sx + sw * (min(pos / length, 1.0) if length else 0.0)
            cr.save()
            cr.set_line_cap(cairo.LINE_CAP_ROUND)
            cr.set_line_width(5)
            cr.set_source_rgba(1, 1, 1, 0.25 * seek_alpha)
            cr.move_to(sx + 8, line_y)
            cr.line_to(sx + sw - 8, line_y)
            cr.stroke()
            draw_hills(cr, sx + 8, at, line_y, 22, self.levels, self.look["wave"], seek_alpha)
            cr.set_source_rgba(1, 1, 1, seek_alpha)
            cr.move_to(sx + 8, line_y)
            cr.line_to(max(sx + 8, at), line_y)
            cr.stroke()
            cr.arc(max(sx + 8, at), line_y, 11 if self.drag is not None else 8, 0, 2 * math.pi)
            cr.fill()
            cr.restore()
            for key, text, right in (("t:" + fmt_time(pos), fmt_time(pos), False),
                                     ("r:" + fmt_time(max(0.0, length - pos)), "-" + fmt_time(max(0.0, length - pos)) if length else "", True)):
                if key not in self.times:
                    if len(self.times) > 8:
                        self.times.clear()
                    self.times[key] = text_surface(f'<span alpha="70%">{text}</span>', face(16), sw / 2,
                                                   "right" if right else "left")
                surf = self.times[key]
                cr.set_source_surface(surf, sx + (sw / 2 if right else 0), line_y + 18)
                cr.paint_with_alpha(seek_alpha)

        # the controls, moving from the pill to under the card
        for kind in ("previous", "play", "next"):
            (x0, y0), (x1, y1) = L[kind]
            glyph = ("pause" if playing else "play") if kind == "play" else kind
            draw_control(cr, glyph, lerp(x0, x1, t), lerp(y0, y1, t), lerp(1.0, 1.25, u))

    def paint_lyrics(self, cr, alpha: float):
        """On the flipped card (already scaled to CARD): the lines set bold, the one being
        sung bright, gliding up as they're sung."""
        import cairo
        n, pad, gap = CARD, 36, 14
        if not self.lyrics:
            return  # still looking: just the blurred cover
        lyrics = self.lyrics[0]
        esc = GLib.markup_escape_text
        if not lyrics:
            surf = self.text("line-none", lambda: text_surface('<span alpha="60%">No lyrics for this one</span>',
                                                               face(24, bold=True), n - 2 * pad, "center"))
            cr.set_source_surface(surf, pad, (n - surf.get_height()) / 2)
            cr.paint_with_alpha(alpha)
            return
        lines = self.lines
        now = self.now_line if "synced" in lyrics else -2

        def line(i):
            return self.line(lines, i)

        cr.push_group()
        if now == -2:  # not synced: from the top, all of it bright
            y = pad
            for i in range(len(lines)):
                if y > n:
                    break
                s = line(i)
                cr.set_source_surface(s, pad, y)
                cr.paint()
                y += s.get_height() + gap
        else:
            # lay the lines out from the gliding position: line `scroll` sits at 36% height
            scroll = self.scroll.value
            base = int(math.floor(scroll)) if scroll >= 0 else 0
            frac = scroll - base if scroll >= 0 else 0
            heights = {}

            def height(i):
                if i not in heights:
                    heights[i] = line(i).get_height() + gap
                return heights[i]

            y = n * 0.36 - frac * (height(base) if 0 <= base < len(lines) else 0)
            i = base
            while i < len(lines) and y < n:
                s = line(i)
                cr.set_source_surface(s, pad, y)
                cr.paint_with_alpha(1.0 if i == now else 0.45)
                y += height(i)
                i += 1
            y = n * 0.36 - frac * (height(base) if 0 <= base < len(lines) else 0)
            i = base - 1
            while i >= 0 and y > 0:
                y -= height(i)
                cr.set_source_surface(line(i), pad, y)
                cr.paint_with_alpha(1.0 if i == now else 0.45)
                i -= 1
        cr.pop_group_to_source()
        fade = cairo.LinearGradient(0, 0, 0, n)
        for at, a in ((0, 0), (0.12, alpha), (0.84, alpha), (1, 0)):
            fade.add_color_stop_rgba(at, 0, 0, 0, a)
        cr.mask(fade)
