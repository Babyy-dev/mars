"""The pill: its glass is the shared CSS (.glass.pill, drawn by GTK underneath), its
contents are painted here from the panel's state and springs: the icon (with its
pop and head-shake), then a level bar and number, or a line of text."""

import math

import cairo
import gi

gi.require_version("PangoCairo", "1.0")
from gi.repository import Gdk, Graphene, Gsk, Gtk, Pango, PangoCairo  # noqa: E402

from mars_shell.shared.tokens import BODY, FONT_TEXT_NAME  # noqa: E402

from . import icons  # noqa: E402
from .icons import ICON, capsule  # noqa: E402

ICON_X = 18          # the icon's left edge in the pill
BAR_X0, BAR_END = 54, 62  # bar's left edge; room right of it for the number
TEXT_END = 22        # room right of a message, or of a bar with no number
TRACK_ALPHA = 0.18   # the bar's empty part

# an "off" icon -> the "on" icon it's drawn as, with a slash through it (so on and
# off are visibly the same thing); and "on" icons drawn as another one
SLASHED = {
    "camera-disabled-symbolic": "camera-photo-symbolic",
    "touchpad-disabled-symbolic": "input-touchpad-symbolic",
    "microphone-disabled-symbolic": "audio-input-microphone-symbolic",
}
ALIAS = {"camera-web-symbolic": "camera-photo-symbolic"}
# padlock icons -> one padlock drawn here, shut or open, so switching between them
# moves the shackle instead of swapping pictures (mars-fn-keys' Fn lock)
PADLOCK = {"changes-prevent-symbolic": False, "changes-allow-symbolic": True}
# icons drawn here rather than taken from the theme, so they follow the level
LEVEL_ICONS = {"speaker", "sun", "keyboard-brightness-symbolic"}


def base_of(state: dict) -> tuple[str, bool]:
    """The picture a pop-up's icon is drawn as, and whether it's the slashed (or the
    open padlock) version of it."""
    icon = state["icon"]
    if state["kind"] != "message":
        return icon, False
    if icon in PADLOCK:  # the slash spring opens the shackle instead
        return "padlock", PADLOCK[icon]
    return SLASHED.get(icon) or ALIAS.get(icon, icon), icon in SLASHED


def clamp(x: float) -> float:
    return min(1.0, max(0.0, x))


class Pill(Gtk.Widget):
    """Paints osd.state with osd's springs; osd is the OsdPanel."""

    __gtype_name__ = "MarsShellOsdPill"

    def __init__(self, osd):
        super().__init__(css_classes=["glass", "pill"])
        self.osd = osd
        self.fg = (1.0, 1.0, 1.0)
        self.icons = {}  # theme icon name -> paintable, for the current colors
        self.font = Pango.FontDescription.from_string(f"{FONT_TEXT_NAME} Semi-Bold")
        self.font.set_absolute_size(BODY * Pango.SCALE)
        self.tnum = Pango.AttrList()
        self.tnum.insert(Pango.attr_font_features_new("tnum 1"))

    def warm_up(self) -> None:
        """Load the font and lay out a number now, so the first pop-up doesn't pay for it."""
        layout = self.create_pango_layout("Fn 0123456789")
        layout.set_font_description(self.font)
        layout.set_attributes(self.tnum)
        layout.get_pixel_extents()

    def recolor(self, fg: Gdk.RGBA) -> None:
        self.fg = (fg.red, fg.green, fg.blue)
        self.icons.clear()

    def do_snapshot(self, snapshot: Gtk.Snapshot) -> None:
        osd, w, h = self.osd, self.get_width(), self.get_height()
        st = osd.state
        if not st:
            return
        fade = clamp(osd.fade.value)
        if fade < 1:
            snapshot.push_opacity(fade)
        self.draw_icon(snapshot, st, w, h)
        cr = snapshot.append_cairo(Graphene.Rect().init(0, 0, w, h))
        if st["kind"] == "level":
            self.draw_level(cr, st, w, h)
        else:
            self.draw_text(cr, st["text"], BAR_X0, w - TEXT_END, h, right=False, alpha=0.9)
        if fade < 1:
            snapshot.pop()

    # ── the icon ──

    def draw_icon(self, snapshot: Gtk.Snapshot, st: dict, w: int, h: int) -> None:
        osd = self.osd
        iy = (h - ICON) / 2
        scale, tilt = 1.0 + osd.pop.value, osd.wobble.value
        reacting = abs(scale - 1) > 1e-3 or abs(tilt) > 1e-3
        if reacting:  # about the icon's centre
            snapshot.save()
            snapshot.translate(Graphene.Point().init(ICON_X + ICON / 2, iy + ICON / 2))
            snapshot.rotate(math.degrees(tilt))
            snapshot.scale(scale, scale)
            snapshot.translate(Graphene.Point().init(-ICON_X - ICON / 2, -iy - ICON / 2))
        base = st["base"]
        if base in LEVEL_ICONS or base == "padlock":
            cr = snapshot.append_cairo(Graphene.Rect().init(0, 0, w, h))
            cr.translate(ICON_X, iy)
            level = osd.bar.value
            if base == "speaker":
                icons.speaker(cr, self.fg, level, clamp(osd.mute.value))
            elif base == "sun":
                icons.sun(cr, self.fg, level)
            elif base == "padlock":
                icons.padlock(cr, self.fg, osd.slash.value)
            else:
                icons.keyboard_light(cr, self.fg, level)
        elif base in SLASHED.values():
            self.slashed_icon(snapshot, base, ICON_X, iy, clamp(osd.slash.value))
        else:
            self.theme_icon(snapshot, base, ICON_X, iy)
        if reacting:
            snapshot.restore()

    def theme_icon(self, snapshot: Gtk.Snapshot, name: str, x: float, y: float) -> None:
        paintable = self.icons.get(name)
        if paintable is None:
            theme = Gtk.IconTheme.get_for_display(Gdk.Display.get_default())
            paintable = self.icons[name] = theme.lookup_icon(
                name, None, ICON, self.get_scale_factor(), Gtk.TextDirection.NONE,
                Gtk.IconLookupFlags.FORCE_SYMBOLIC)
        fg = Gdk.RGBA()
        fg.red, fg.green, fg.blue, fg.alpha = (*self.fg, 1.0)
        snapshot.save()
        snapshot.translate(Graphene.Point().init(x, y))
        paintable.snapshot_symbolic(snapshot, ICON, ICON, [fg])
        snapshot.restore()

    def slashed_icon(self, snapshot: Gtk.Snapshot, name: str, x: float, y: float, t: float) -> None:
        """A theme icon with a slash drawn t of the way through it, a gap either side."""
        if t <= 0.01:
            self.theme_icon(snapshot, name, x, y)
            return
        box = Graphene.Rect().init(x - 2, y - 2, ICON + 4, ICON + 4)
        snapshot.push_mask(Gsk.MaskMode.INVERTED_ALPHA)
        cr = snapshot.append_cairo(box)  # the mask: where the icon is cut away
        cr.translate(x, y)
        cr.set_line_cap(cairo.LINE_CAP_ROUND)
        cr.set_line_width(4.6)
        icons.slash_path(cr, t)
        cr.stroke()
        snapshot.pop()
        self.theme_icon(snapshot, name, x, y)
        snapshot.pop()
        cr = snapshot.append_cairo(box)
        cr.translate(x, y)
        cr.set_source_rgb(*self.fg)
        cr.set_line_cap(cairo.LINE_CAP_ROUND)
        cr.set_line_width(1.8)
        icons.slash_path(cr, t)
        cr.stroke()

    # ── the level and the text ──

    def draw_level(self, cr, st: dict, w: int, h: int) -> None:
        osd = self.osd
        value, muted = clamp(osd.bar.value), clamp(osd.mute.value)
        x0, x1 = BAR_X0, w - (BAR_END if st["number"] else TEXT_END)
        thick, y = 5.0 + 3.0 * max(0.0, osd.grow.value), h / 2
        steps = st.get("steps") or 0
        if steps:
            gap = 4.0
            seg = (x1 - x0 - gap * (steps - 1)) / steps
            for i in range(steps):
                sx = x0 + i * (seg + gap)
                cr.set_source_rgba(*self.fg, TRACK_ALPHA)
                capsule(cr, sx, y - thick / 2, seg, thick)
                cr.fill()
                self.fill_bar(cr, sx, y - thick / 2, seg * clamp(value * steps - i), thick, 1.0)
        else:
            cr.set_source_rgba(*self.fg, TRACK_ALPHA)
            capsule(cr, x0, y - thick / 2, x1 - x0, thick)
            cr.fill()
            self.fill_bar(cr, x0, y - thick / 2, (x1 - x0) * value, thick, 1.0 - 0.6 * muted)
        if st["number"]:
            self.draw_text(cr, str(round(value * 100)), x1, w - 20, h, right=True,
                           alpha=0.85 - 0.45 * muted, tnum=True)

    def fill_bar(self, cr, x, y, w, h, alpha) -> None:
        """A fill of w px: a capsule, fading in rather than shrinking past its round end."""
        if w <= 0:
            return
        cr.set_source_rgba(*self.fg, alpha * min(1.0, w / h))
        capsule(cr, x, y, w, h)
        cr.fill()

    def draw_text(self, cr, text: str, x0: float, x1: float, h: int, right: bool,
                  alpha: float, tnum: bool = False) -> None:
        layout = PangoCairo.create_layout(cr)
        layout.set_font_description(self.font)
        if tnum:  # the number keeps its width as it counts
            layout.set_attributes(self.tnum)
        layout.set_text(text, -1)
        layout.set_width(int((x1 - x0) * Pango.SCALE))
        layout.set_ellipsize(Pango.EllipsizeMode.END)
        layout.set_alignment(Pango.Alignment.RIGHT if right else Pango.Alignment.LEFT)
        _, logical = layout.get_pixel_extents()
        cr.set_source_rgba(*self.fg, alpha)
        cr.move_to(x0, (h - logical.height) / 2)
        PangoCairo.show_layout(cr, layout)
