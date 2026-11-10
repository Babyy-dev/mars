"""Settings-style rows: rounded groups of rows with hairlines between them (mars-vpn's
look, which mars-wifi shares; mars-vpn moves onto this when it joins the host).

The classes they carry (.group, .row, .lead, .sub, .value, .chev, .check, .trail) are
styled by the panel's own CSS (ROWS_CSS below, which a panel adds to its css), so a panel
that doesn't use rows never sees them.
"""

from gi.repository import Gtk, Pango

END = Pango.EllipsizeMode.END
GLYPH_NEXT = "\U000F0142"

ROWS_CSS = """
.group { background-color: alpha(@fg, 0.07); border-radius: 14px; }
separator.sep { min-height: 1px; background-color: alpha(@fg, 0.09); margin: 0 10px; }
.row  { padding: 0 10px; min-height: 36px; }
.row.tall  { min-height: 48px; }
.row.short { min-height: 32px; }
.row.click:hover { background-color: alpha(@fg, 0.05); }
.row.pending { background-color: alpha(@accent, 0.16); }

.lead { min-width: 28px; margin-right: 10px; font-size: 16px; color: alpha(@fg, 0.75); }
.lead.badge {
  min-height: 28px; border-radius: 99px; font-size: 15px;
  background-color: alpha(@fg, 0.13); color: alpha(@fg, 0.85);
  transition: background-color 180ms ease, color 180ms ease;
}
.lead.badge.on    { background-color: @accent; color: @bg; }
.lead.badge.alert { background-color: @red; color: @bg; }

.strong { font-weight: 600; }
.sub    { font-size: 12px; color: alpha(@fg, 0.62); }
.value  { font-size: 13px; color: alpha(@fg, 0.62); margin-left: 8px; }
.chev   { min-width: 12px; margin-left: 6px; font-size: 12px; color: alpha(@fg, 0.4); }
.check  { min-width: 16px; margin-left: 8px; font-size: 14px; color: @accent; }
.trail  { margin-left: 10px; }
.accent { color: @accent; }
.danger { color: @red; }

.header { font-size: 12px; font-weight: 600; color: alpha(@fg, 0.6); margin: 14px 10px 6px; }
.header.first { margin-top: 0; }
.footer { font-size: 12px; color: alpha(@fg, 0.6); margin: 6px 10px 0; }

/* sub-page navigation */
.navbar { min-height: 28px; margin-bottom: 10px; }
button.back {
  background: transparent; border: none; box-shadow: none; outline: none;
  min-height: 28px; padding: 0 8px 0 4px; margin: 0; border-radius: 8px;
}
button.back:hover { background-color: alpha(@fg, 0.08); }
button.back label { color: @accent; }
.navtitle { font-weight: 600; }

switch { background: alpha(@fg, 0.2); margin: 0; }
switch:checked { background: @accent; }
switch:disabled { opacity: 0.5; }
switch slider { background: white; box-shadow: 0 1px 2px alpha(black, 0.35); margin: 2px; }
scrolledwindow, viewport { background: transparent; }
"""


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

    def add(self, widget: Gtk.Widget) -> Gtk.Widget:
        if self.count:
            self.box.append(Gtk.Separator(css_classes=["sep"]))
        self.box.append(widget)
        self.count += 1
        return widget

    def clear(self):
        while child := self.box.get_first_child():
            self.box.remove(child)
        self.count = 0


class Row:
    """lead | title over sub | value | check | extra | trail | chevron. Parts left as None
    aren't there."""

    def __init__(self, title: str = "", *, lead: str | None = None, lead_cls: str = "", sub: str | None = None,
                 value: str | None = None, trail: Gtk.Widget | None = None, chevron: bool = False,
                 check: bool = False, extra: Gtk.Widget | None = None, size: str = "",
                 title_cls: tuple = (), on_click=None):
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
            self.value = label(value, "value", xalign=1, ellipsize=END, max_width_chars=22,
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
