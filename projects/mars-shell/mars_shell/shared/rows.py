"""Settings-style rows: rounded groups of rows with hairlines between them (mars-vpn's
look, which mars-wifi shares; mars-vpn moves onto this when it joins the host).

The classes they carry (.group, .row, .lead, .sub, .value, .chev, .check, .trail) are
styled by CSS below, part of the shared look (theme.py).
"""

from gi.repository import Gtk, Pango

from .tokens import CONTROL, DIVIDER, FILL, FONT_MONO, HOVER, INNER, PILL, SECONDARY, SECONDARY_ALPHA, SELECTED

END = Pango.EllipsizeMode.END
GLYPH_NEXT = "\U000F0142"

# Shared like everything else in the design system: theme.py adds this to BASE, so any
# panel can use rows without asking for them.
CSS = f"""
.group {{ background-color: alpha(@fg, {FILL}); border-radius: {INNER}px; }}
separator.sep {{ min-height: 1px; background-color: alpha(@fg, {DIVIDER}); margin: 0 10px; }}
separator.sep.indent {{ margin-left: 48px; }}  /* row padding 10 + lead 28 + its gap 10 */
.row  {{ padding: 0 10px; min-height: 36px; }}
.row.tall  {{ min-height: 48px; }}
.row.short {{ min-height: 32px; }}
.row.click:hover {{ background-color: alpha(@fg, {HOVER}); }}
.row.pending {{ background-color: alpha(@fg, {SELECTED}); }}

.lead {{ min-width: 28px; margin-right: 10px; font-family: {FONT_MONO}; font-size: 16px; color: alpha(@fg, 0.75); }}
.lead.badge {{
  min-height: 28px; border-radius: {PILL}px; font-size: 15px;
  background-color: alpha(@fg, 0.13); color: alpha(@fg, 0.85);
  transition: background-color 180ms ease, color 180ms ease;
}}
.lead.badge.on    {{ background-color: @accent; color: @bg; }}
.lead.badge.alert {{ background-color: @red; color: @bg; }}

.row .value {{ color: alpha(@fg, {SECONDARY_ALPHA}); margin-left: 8px; }}
.chev   {{ min-width: 12px; margin-left: 6px; font-family: {FONT_MONO}; font-size: 12px; color: alpha(@fg, 0.4); }}
.check  {{ min-width: 16px; margin-left: 8px; font-family: {FONT_MONO}; font-size: 14px; color: @accent; }}
.trail  {{ margin-left: 10px; }}
/* Geist's 13 px line box is 17 px tall (title + sub: 33): centred in an even row (32/36/48)
   the half pixel left over is floored, and text sits ~0.5 px high. Measured back to ~0. */
.row > box > label, .row > .value, .row > .check, .row > .lead:not(.badge):not(.flag),
.row .chev {{ transform: translateY(0.5px); }}

.header {{ margin: 14px 10px 6px; }}
.header.first {{ margin-top: 0; }}
/* a list's header with something at its right (a spinner while it searches) */
.headerbox {{ margin: 14px 10px 6px; min-height: 24px; }}
.headerbox .header {{ margin: 0; }}
spinner {{ min-width: 14px; min-height: 14px; color: alpha(@fg, 0.55); }}
.headerbox spinner {{ margin-right: 5px; }}
.row spinner {{ margin-left: 8px; }}
.footer {{ font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); margin: 6px 10px 0; }}

/* sub-page navigation */
.navbar {{ min-height: 28px; margin-bottom: 10px; }}
button.back {{
  background: transparent; border: none; box-shadow: none; outline: none;
  min-height: 28px; padding: 0 8px 0 4px; margin: 0; border-radius: {CONTROL}px;
}}
button.back:hover {{ background-color: alpha(@fg, 0.08); }}
button.back label {{ color: @accent; }}
.navtitle {{ font-weight: 600; }}
"""
ROWS_CSS = ""  # (was added to a panel's css; theme.py has it in BASE now)


def label(text: str = "", *classes: str, **kw) -> Gtk.Label:
    return Gtk.Label(label=text, css_classes=list(classes), xalign=kw.pop("xalign", 0), **kw)


def box(vertical: bool = False, *classes: str, **kw) -> Gtk.Box:
    orientation = Gtk.Orientation.VERTICAL if vertical else Gtk.Orientation.HORIZONTAL
    return Gtk.Box(orientation=orientation, css_classes=list(classes), **kw)


class Group:
    """A rounded block of rows with inset hairlines between them."""

    def __init__(self, parent: Gtk.Box):
        self.box = box(True, "group")
        self.box.set_overflow(Gtk.Overflow.HIDDEN)  # row hover fills keep the rounded corners
        parent.append(self.box)
        self.count = 0

    def add(self, widget: Gtk.Widget, indent: bool = False) -> Gtk.Widget:
        """indent: the hairline above it starts at the text column, past the lead icon
        (Apple's inset separators, for rows that have one)."""
        if self.count:
            self.box.append(Gtk.Separator(css_classes=["sep", "indent"] if indent else ["sep"]))
        self.box.append(widget)
        self.count += 1
        return widget

    def clear(self):
        while child := self.box.get_first_child():
            self.box.remove(child)
        self.count = 0


class Row:
    """lead | title over sub | value | check | extra | trail | chevron. Parts left as None
    aren't there. value_cls: extra classes for the value ("num" for one that changes)."""

    def __init__(self, title: str = "", *, lead: str | None = None, lead_cls: str = "", sub: str | None = None,
                 value: str | None = None, trail: Gtk.Widget | None = None, chevron: bool = False,
                 check: bool = False, extra: Gtk.Widget | None = None, size: str = "",
                 title_cls: tuple = (), value_cls: tuple = (), on_click=None):
        self.widget = box(False, "row", *([size] if size else []))
        self.lead = None
        if lead is not None:
            self.lead = label(lead, "lead", *([lead_cls] if lead_cls else []), xalign=0.5,
                              valign=Gtk.Align.CENTER)
            self.widget.append(self.lead)
        text = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        self.title = label(title, *title_cls, ellipsize=END)
        text.append(self.title)
        self.sub = None
        if sub is not None:
            self.sub = label(sub, "sub", ellipsize=END)
            text.append(self.sub)
        self.widget.append(text)
        self.value = None
        if value is not None:
            self.value = label(value, "value", *value_cls, xalign=1, ellipsize=END, max_width_chars=22,
                               valign=Gtk.Align.CENTER)
            self.widget.append(self.value)
        self.check = None
        if check:
            self.check = label("", "check", xalign=0.5, valign=Gtk.Align.CENTER)
            self.widget.append(self.check)
        if extra is not None:
            self.widget.append(extra)
        if trail is not None:
            trail.add_css_class("trail")
            trail.set_valign(Gtk.Align.CENTER)
            self.widget.append(trail)
        if chevron:
            self.widget.append(label(GLYPH_NEXT, "chev", xalign=0.5, valign=Gtk.Align.CENTER))
        if on_click:
            self.widget.add_css_class("click")
            click = Gtk.GestureClick()
            # "released" only comes if no button inside the row took the click
            click.connect("released", lambda *_: on_click())
            self.widget.add_controller(click)
