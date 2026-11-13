"""Settings-style rows: rounded groups of rows with hairlines between them (mars-vpn's
look, which mars-wifi shares; mars-vpn moves onto this when it joins the host).

The classes they carry (.group, .row, .lead, .sub, .value, .chev, .check, .trail) are
styled by CSS below, part of the shared look (theme.py).
"""

from gi.repository import Gtk, Pango

from .tokens import (BADGE_ALPHA, CONTROL, DIVIDER, FILL, FONT_MONO, HOVER, INNER, PILL, SECONDARY,
                     SECONDARY_ALPHA, SELECTED, SLIDE_MS, STATE_MS, TERTIARY_ALPHA)

END = Pango.EllipsizeMode.END
GLYPH_NEXT = "\U000F0142"
GLYPH_BACK = "\U000F0141"
LEAD_ICON = 24    # px, an app's icon as a row's lead
TEXT_INDENT = 48  # px from a row's edge to its text, past the lead: row padding 10 + lead 28 + gap 10

# Shared like everything else in the design system: theme.py adds this to BASE, so any
# panel can use rows without asking for them.
CSS = f"""
.group {{ background-color: alpha(@fg, {FILL}); border-radius: {INNER}px; }}
separator.sep {{ min-height: 1px; background-color: alpha(@fg, {DIVIDER}); margin: 0 10px; }}
separator.sep.indent {{ margin-left: {TEXT_INDENT}px; }}  /* inset hairline, starting at the text */
.row  {{ padding: 0 10px; min-height: 36px; }}
.row.tall  {{ min-height: 48px; }}
.row.short {{ min-height: 32px; }}
.row.click:hover, .row.click.held {{ background-color: alpha(@fg, {HOVER}); }}  /* (held: its menu is open) */
.row.pending {{ background-color: alpha(@fg, {SELECTED}); }}

.lead {{ min-width: 28px; margin-right: 10px; font-family: {FONT_MONO}; font-size: 16px; color: alpha(@fg, 0.75); }}
/* a badge: a round glyph, filled with @accent when it's on. As a row's lead (a label), or
   a button of its own (button.badge: a toggle, Do Not Disturb). No background-image: GTK's
   own theme paints a gradient on every button, over the fill (the "on" accent included). */
.badge, .lead.badge, button.badge {{
  min-width: 28px; min-height: 28px; padding: 0; border: none; box-shadow: none; outline: none;
  background-image: none;
  border-radius: {PILL}px; font-family: {FONT_MONO}; font-size: 15px;
  background-color: alpha(@fg, {BADGE_ALPHA}); color: alpha(@fg, 0.85);
  transition: background-color {STATE_MS}ms ease, color {STATE_MS}ms ease;
}}
button.badge label {{ font-family: {FONT_MONO}; font-size: 15px; color: alpha(@fg, 0.85); }}
/* small: a mark on a face's corner (a "+", a raised hand), ringed in the ground's colour */
.badge.small {{ min-width: 18px; min-height: 18px; font-size: 11px; box-shadow: 0 0 0 2px @bg; }}
.badge.on, .lead.badge.on, button.badge.on {{ background-color: @accent; color: @bg; }}
button.badge.on label {{ color: @bg; }}
.badge.alert, .lead.badge.alert {{ background-color: @red; color: @bg; }}
/* waiting on you (a Claude session asking): orange, apart from @accent's "on" */
.badge.attention, .lead.badge.attention {{ background-color: @orange; color: @bg; }}
button.badge:hover {{ background-color: alpha(@fg, {BADGE_ALPHA + HOVER}); }}
button.badge.on:hover {{ background-color: shade(@accent, 1.08); }}

.row .value {{ color: alpha(@fg, {SECONDARY_ALPHA}); margin-left: 8px; }}
.chev   {{ min-width: 12px; margin-left: 6px; font-family: {FONT_MONO}; font-size: {SECONDARY}px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
.check  {{ min-width: 16px; margin-left: 8px; font-family: {FONT_MONO}; font-size: 14px; color: @accent; }}
.trail  {{ margin-left: 10px; }}
/* Geist's 13 px line box is 17 px tall (title + sub: 33): centred in an even row (32/36/48)
   the half pixel left over is floored, and text sits ~0.5 px high. Measured back to ~0. */
.row > box > label, .row > box > box > .sub, .row > .value, .row > .check, .row > .lead:not(.badge):not(.flag),
.row .chev {{ transform: translateY(0.5px); }}

.header {{ margin: 14px 10px 6px; }}
.header.first {{ margin-top: 0; }}
/* a list's header with something at its right (a spinner while it searches) */
.headerbox {{ margin: 14px 10px 6px; min-height: 24px; }}
.headerbox .header {{ margin: 0; }}
spinner {{ min-width: 14px; min-height: 14px; color: alpha(@fg, 0.55); }}
.headerbox spinner {{ margin-right: 5px; }}
.row spinner {{ margin-left: 8px; }}
.row spinner.sublead {{ margin: 0 4px 0 0; min-height: 0; }}
/* a GlyphSpinner is a fixed box (it never measures its glyph); 1.5x the text it leads */
spinner.glyphs {{ min-width: 21px; font-size: 21px; }}
.row spinner.glyphs.sublead {{ min-width: 18px; font-size: 18px; }}
.footer {{ font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); margin: 6px 10px 0; }}
/* a row's value being edited where it is (InlineEdit): the same text, in a field */
.row text.inline {{
  margin-left: 8px; padding: 3px 8px; border-radius: {CONTROL}px; caret-color: @accent;
  background-color: alpha(@fg, {FILL}); border: 1px solid alpha(@accent, 0.55);
}}
.row text.inline.error {{ border-color: @red; }}
/* something a row asks for, opened under it in line with its text (a Wi-Fi password, a
   pairing code) */
.ask {{ padding: 2px 10px 10px {TEXT_INDENT}px; }}

/* sub-page navigation (Pages); button.back's reset and hover are theme.py's */
.navbar {{ min-height: 28px; margin-bottom: 10px; }}
button.back {{ min-height: 28px; padding: 0 8px 0 4px; margin: 0; border-radius: {CONTROL}px; }}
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
        (an inset separator, for rows that have one)."""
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
    aren't there. The lead is a glyph (lead), or an app's icon (icon). value_cls: extra classes for the value ("num" for one that changes).
    sub_lead: a small widget at the start of the sub's line (a spinner: "✳ Running the tests")."""

    def __init__(self, title: str = "", *, lead: str | None = None, lead_cls: str = "", icon=None,
                 sub: str | None = None, sub_lead: Gtk.Widget | None = None,
                 value: str | None = None, trail: Gtk.Widget | None = None, chevron: bool = False,
                 check: bool = False, extra: Gtk.Widget | None = None, size: str = "",
                 title_cls: tuple = (), value_cls: tuple = (), on_click=None):
        self.widget = box(False, "row", *([size] if size else []))
        self.lead = None
        if lead is not None:
            self.lead = label(lead, "lead", *([lead_cls] if lead_cls else []), xalign=0.5,
                              valign=Gtk.Align.CENTER)
            self.widget.append(self.lead)
        elif icon is not None:  # an app's icon in the lead's place (a theme name or a GIcon)
            self.lead = Gtk.Image(css_classes=["lead", "app"], pixel_size=LEAD_ICON, valign=Gtk.Align.CENTER,
                                  **({"icon_name": icon} if isinstance(icon, str) else {"gicon": icon}))
            self.widget.append(self.lead)
        text = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        # max_width_chars=1: the title and sub ask for no width of their own and are cut to
        # what the card gives them, so a long name or message can't widen the card
        self.title = label(title, *title_cls, ellipsize=END, max_width_chars=1)
        text.append(self.title)
        self.sub = None
        if sub is not None:
            self.sub = label(sub, "sub", ellipsize=END, hexpand=True, xalign=0, max_width_chars=1)
            if sub_lead is not None:
                sub_lead.add_css_class("sublead")
                line = box(False)
                line.append(sub_lead)
                line.append(self.sub)
                text.append(line)
            else:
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


class InlineEdit:
    """A row's value, edited where it shows: begin() swaps the value for a field holding
    the same text. Return or clicking away commits (on_commit(text) -> "" to close, or why
    it can't be had: the field stays open, marked, and on_error(why) says so), Escape (the
    panel's on_key calls cancel(), its key controller sees keys first) puts it back.
    on_done() follows either way, for a panel that swaps a row's buttons while it edits."""

    def __init__(self, row: Row, on_commit, *, on_done=None, on_error=None, mono: bool = False,
                 max_length: int = 0):
        self.row, self.on_commit, self.on_done, self.on_error = row, on_commit, on_done, on_error
        # asks for next to no width of its own, so the card doesn't widen, and fills the rest
        self.field = Gtk.Text(css_classes=["inline", *(["mono"] if mono else [])], xalign=1, hexpand=True,
                              width_chars=1, max_width_chars=1, max_length=max_length, visible=False,
                              valign=Gtk.Align.CENTER)
        row.widget.insert_child_after(self.field, row.value)
        self.field.connect("activate", lambda _t: self.commit())
        self.field.connect("changed", lambda _t: self.field.remove_css_class("error"))
        focus = Gtk.EventControllerFocus()
        focus.connect("leave", lambda _c: self.commit(leaving=True))
        self.field.add_controller(focus)
        self.was = None  # the text it began with, while editing

    @property
    def editing(self) -> bool:
        return self.was is not None

    def begin(self, text: str) -> None:
        if self.editing:
            return
        self.was = text
        self.field.set_text(text)
        self.field.remove_css_class("error")
        self.row.value.set_visible(False)
        self.row.title.get_parent().set_hexpand(False)  # the field takes all the room there is
        self.field.set_visible(True)
        self.field.grab_focus()
        self.field.set_position(-1)

    def set_text(self, text: str) -> None:
        """Replace what's typed (a suggestion), still editing."""
        self.field.set_text(text)
        self.field.set_position(-1)

    def commit(self, leaving: bool = False) -> None:
        if not self.editing:
            return
        text = self.field.get_text()
        if text != self.was:
            if why := self.on_commit(text):
                if self.on_error:
                    self.on_error(why)
                if leaving:  # clicked away from something that can't be had: let it go
                    self.end()
                else:
                    self.field.add_css_class("error")
                return
        self.end()

    def cancel(self) -> None:
        if self.editing:
            self.end()

    def end(self) -> None:
        self.was = None
        self.field.set_visible(False)
        self.row.title.get_parent().set_hexpand(True)
        self.row.value.set_visible(True)
        if self.on_done:
            self.on_done()


class Pages:
    """A card's pages: "main", and sub-pages that slide in from the right under a navbar
    (a back button named after the main page, the page's title in the middle). Escape and
    the back button call on_back(), which decides where back goes (usually go("main")).

        self.pages = Pages(card, "Wi-Fi", self.back)
        main = self.pages.page("main")
        saved = self.pages.page("saved", "Saved Networks")   # saved.title, saved.back
        self.pages.go("saved")       # slides in; go("main") slides back
        self.pages.jump("main")      # no slide (on open)
    """

    def __init__(self, parent: Gtk.Box, back_label: str, on_back, *, vhomogeneous: bool = False,
                 interpolate_size: bool = True):
        self.back_label, self.on_back = back_label, on_back
        self.stack = Gtk.Stack(hhomogeneous=True, vhomogeneous=vhomogeneous,
                               interpolate_size=interpolate_size, transition_duration=SLIDE_MS)
        parent.append(self.stack)

    def page(self, name: str, title: str | None = None) -> Gtk.Box:
        page = box(True, valign=Gtk.Align.START)
        if title is not None:
            bar = Gtk.CenterBox(css_classes=["navbar"])
            back = Gtk.Button(css_classes=["back"], valign=Gtk.Align.CENTER)
            inner = box(False, spacing=2)
            inner.append(label(GLYPH_BACK, "glyph", valign=Gtk.Align.CENTER))
            back.label = label(self.back_label, valign=Gtk.Align.CENTER)
            inner.append(back.label)
            back.set_child(inner)
            back.connect("clicked", lambda _b: self.on_back())
            bar.set_start_widget(back)
            page.title = label(title, "navtitle", ellipsize=END, max_width_chars=20)
            bar.set_center_widget(page.title)
            page.back = back
            page.append(bar)
        self.stack.add_named(page, name)
        return page

    @property
    def current(self) -> str:
        return self.stack.get_visible_child_name()

    def go(self, name: str, forward: bool | None = None) -> None:
        """Slide to `name`: in from the right (deeper), or back from the left. forward
        defaults to "not main"."""
        if forward is None:
            forward = name != "main"
        self.stack.set_transition_type(Gtk.StackTransitionType.SLIDE_LEFT if forward
                                       else Gtk.StackTransitionType.SLIDE_RIGHT)
        self.stack.set_visible_child_name(name)

    def jump(self, name: str) -> None:
        """Show `name` without a slide (as the card opens)."""
        self.stack.set_transition_type(Gtk.StackTransitionType.NONE)
        self.stack.set_visible_child_name(name)
