"""The OSD's own icons, drawn with cairo so they can follow a level or a spring: a
speaker whose waves light up, a sun whose rays grow, the keyboard light, a padlock whose
shackle lifts, and the slash that turns any icon off. Each draws into a 22 px square at
the origin, in fg (r, g, b)."""

import math

import cairo

ICON = 22


def smoothstep(a: float, b: float, x: float) -> float:
    t = min(1.0, max(0.0, (x - a) / (b - a)))
    return t * t * (3 - 2 * t)


def capsule(cr, x, y, w, h) -> None:
    r = h / 2
    w = max(w, h)
    cr.new_sub_path()
    cr.arc(x + w - r, y + r, r, -math.pi / 2, math.pi / 2)
    cr.arc(x + r, y + r, r, math.pi / 2, 3 * math.pi / 2)
    cr.close_path()


def slash_path(cr, t: float) -> None:
    """The slash through an icon, drawn t (0..1) of the way from its top left."""
    cr.move_to(3.5, 3.5)
    cr.line_to(3.5 + 16 * t, 3.5 + 16 * t)


def slash(cr, fg, t: float) -> None:
    """Cut a gap through what's drawn (in a group), then the slash itself in it."""
    cr.set_line_cap(cairo.LINE_CAP_ROUND)
    cr.set_operator(cairo.OPERATOR_DEST_OUT)
    cr.set_line_width(4.6)
    slash_path(cr, t)
    cr.stroke()
    cr.set_operator(cairo.OPERATOR_OVER)
    cr.set_source_rgb(*fg)
    cr.set_line_width(1.8)
    slash_path(cr, t)
    cr.stroke()


def speaker(cr, fg, level: float, muted: float) -> None:
    """A speaker whose three waves light up with the level; muting (0..1) fades them and
    draws a slash through it."""
    r, g, b = fg
    cr.push_group()
    cr.set_line_join(cairo.LINE_JOIN_ROUND)
    cr.set_line_cap(cairo.LINE_CAP_ROUND)
    cr.move_to(2.5, 8.6)
    cr.line_to(6.2, 8.6)
    cr.line_to(10.6, 4.6)
    cr.line_to(10.6, 17.4)
    cr.line_to(6.2, 13.4)
    cr.line_to(2.5, 13.4)
    cr.close_path()
    cr.set_source_rgb(r, g, b)
    cr.set_line_width(1.4)
    cr.fill_preserve()
    cr.stroke()
    cr.set_line_width(1.8)
    for i, radius in enumerate((3.6, 6.6, 9.6)):
        lit = smoothstep(i / 3 - 0.02, i / 3 + 0.14, level) if level > 0.004 else 0.0
        alpha = (0.22 + 0.78 * lit) * (1 - muted)
        if alpha <= 0.01:
            continue
        cr.set_source_rgba(r, g, b, alpha)
        span = 0.78 - 0.06 * i
        cr.arc(11.2, 11, radius, -span, span)
        cr.stroke()
    if muted > 0.01:
        slash(cr, fg, muted)
    cr.pop_group_to_source()
    cr.paint()


def sun(cr, fg, level: float) -> None:
    """A sun whose rays grow and brighten with the level."""
    r, g, b = fg
    level = min(1.0, max(0.0, level))
    cx = cy = ICON / 2
    cr.set_source_rgb(r, g, b)
    cr.arc(cx, cy, 3.4 + 0.8 * level, 0, 2 * math.pi)
    cr.fill()
    cr.set_line_cap(cairo.LINE_CAP_ROUND)
    cr.set_line_width(1.8)
    inner, length = 6.6, 1.2 + 2.8 * level
    cr.set_source_rgba(r, g, b, 0.45 + 0.55 * level)
    for i in range(8):
        a = i * math.pi / 4
        cr.move_to(cx + inner * math.cos(a), cy + inner * math.sin(a))
        cr.line_to(cx + (inner + length) * math.cos(a), cy + (inner + length) * math.sin(a))
    cr.stroke()


def keyboard_light(cr, fg, level: float) -> None:
    """A half sun rising over a row of keys; its rays grow and brighten with the level,
    like the screen's sun."""
    r, g, b = fg
    level = min(1.0, max(0.0, level))
    cx, cy = ICON / 2, 13.2
    cr.set_line_cap(cairo.LINE_CAP_ROUND)
    cr.set_source_rgb(r, g, b)
    cr.arc(cx, cy, 2.8 + 0.7 * level, math.pi, 2 * math.pi)  # the half sun
    cr.close_path()
    cr.fill()
    cr.set_line_width(1.8)
    for x0, x1 in ((3.5, 6.5), (9.5, 12.5), (15.5, 18.5)):  # the keys
        cr.move_to(x0, 18.4)
        cr.line_to(x1, 18.4)
    cr.stroke()
    inner, length = 5.6, 1.0 + 2.6 * level
    cr.set_source_rgba(r, g, b, 0.35 + 0.65 * level)
    for i in range(5):
        a = math.pi + i * math.pi / 4  # left, up-left, up, up-right, right
        cr.move_to(cx + inner * math.cos(a), cy + inner * math.sin(a))
        cr.line_to(cx + (inner + length) * math.cos(a), cy + (inner + length) * math.sin(a))
    cr.stroke()


def padlock(cr, fg, opened: float) -> None:
    """A padlock whose shackle lifts out of the left of its body as it opens (the right
    leg stays in): 0 shut, 1 open. The spring's overshoot is let through, a little: the
    shackle flicks past open, and knocks down into the body as it shuts."""
    r, g, b = fg
    lift = 3.2 * min(1.2, max(-0.15, opened))
    cr.push_group()
    cr.set_source_rgb(r, g, b)
    cr.new_sub_path()  # the body, a rounded rectangle
    x0, y0, x1, y1, rad = 4.0, 10.0, 18.0, 19.5, 2.4
    cr.arc(x1 - rad, y0 + rad, rad, -math.pi / 2, 0)
    cr.arc(x1 - rad, y1 - rad, rad, 0, math.pi / 2)
    cr.arc(x0 + rad, y1 - rad, rad, math.pi / 2, math.pi)
    cr.arc(x0 + rad, y0 + rad, rad, math.pi, 3 * math.pi / 2)
    cr.close_path()
    cr.fill()
    cr.set_operator(cairo.OPERATOR_CLEAR)  # the keyhole
    cr.arc(11.0, 14.2, 1.4, 0, 2 * math.pi)
    cr.fill()
    cr.rectangle(10.4, 14.2, 1.2, 2.6)
    cr.fill()
    cr.pop_group_to_source()
    cr.paint()
    cr.set_source_rgb(r, g, b)  # the shackle: right leg up, over, left leg down
    cr.set_line_width(1.9)
    cr.set_line_cap(cairo.LINE_CAP_ROUND)
    top = 7.0 - lift
    cr.move_to(15.0, 10.0)
    cr.line_to(15.0, top)
    cr.arc_negative(11.0, top, 4.0, 0, math.pi)
    cr.line_to(7.0, 10.0 - lift)
    cr.stroke()
