"""Colors and the look every panel shares: the design system as CSS.

colors.css (rendered by mars-theme) defines @bg, @fg, @accent and the rest; the fallback
covers a machine where mars-theme hasn't run yet. BASE is unscoped: every window in
mars-shell is ours, so it styles them all, and each panel's own CSS (scoped, css.py)
only adds what's truly its own (sizes, a chart's colors). If two panels would write the
same rule, it belongs here instead. The numbers come from tokens.py.
"""

import os
from pathlib import Path

from gi.repository import Gdk, Gtk

from .rows import CSS as ROWS
from .tokens import (BLUR, BODY, CAPTION, CARD, CONTROL, DISPLAY, DIVIDER, FILL, FONT_MONO,
                     FONT_TEXT, GLASS_ALPHA, GLYPH, GLYPH_ALPHA, GLYPH_VACANT, HAIRLINE_ALPHA,
                     HEADLINE, HOVER, HOVER_BARE, INNER, PAD, PILL, QUIET_ALPHA, SCRIM_ALPHA,
                     SCRIM_BLUR, SCROLLBAR_ALPHA, SECONDARY, SECONDARY_ALPHA, SELECTED, SHADOW,
                     SHADOW_PACKED, SMALL, STATE_MS, TERTIARY_ALPHA, TITLE, TRACK_ALPHA)

COLORS_CSS = Path.home() / ".config/mars/theme/colors.css"
FALLBACK = ("@define-color bg #2E3440; @define-color fg #D8DEE9; @define-color accent #88C0D0;"
            "@define-color green #A3BE8C; @define-color red #BF616A; @define-color yellow #EBCB8B;")

BASE = f"""
window {{ background: transparent; font-size: {BODY}px; }}  /* sizes inherit from here */
/* a normal window (window.app_window): an opaque ground under the same rows and groups;
   Hyprland draws its edge and blur, so no .glass */
window.app {{ background-color: @bg; }}
/* a layer that only catches clicks (the emoji picker's click-outside layer): GTK draws
   nothing for a window with nothing visible in it, so it never maps and catches nothing.
   One step of alpha is drawn but can't be seen. */
window.catcher {{ background-color: rgba(0, 0, 0, 0.004); }}
* {{ font-family: {FONT_TEXT}; color: @fg; }}
.glyph, .mono {{ font-family: {FONT_MONO}; }}
.num {{ font-feature-settings: "tnum"; }}  /* figures of one width: a changing number holds still */
scrolledwindow, viewport {{ background: transparent; }}
/* GTK's overshoot (a dark band and a glow at a list's end) is gone: elastic.py stretches instead */
scrolledwindow > overshoot.top, scrolledwindow > overshoot.bottom,
scrolledwindow > overshoot.left, scrolledwindow > overshoot.right {{ background: none; }}

/* ── glass: every floating surface ──
   Opaque enough to read on any wallpaper, blurred behind, a hairline edge and one soft
   shadow (it needs SHADOW_ROOM around it).
   The blur: GTK 4.24 works out from what it draws where a backdrop-filter is, and asks
   Hyprland to blur behind exactly that (ext-background-effect), in step with each frame.
   That's the only blur a GTK layer gets: Hyprland's blur layer rules don't apply to a
   surface that can ask for its own. GTK also blurs, itself, whatever its window drew
   before (nothing: our windows are clear), again under every pixel that changes inside
   the glass. For a card that's ~0.7 ms of CPU a frame, fine; for a full-screen .scrim
   under a card springing in, it was half the frames late. Hence: nothing that moves sits
   on a .scrim (shared.frost puts it on a layer of its own). */
.glass {{
  background-color: alpha(@bg, {GLASS_ALPHA});
  backdrop-filter: blur({BLUR}px);
  border: 1px solid alpha(@fg, {HAIRLINE_ALPHA});
  border-radius: {CARD}px;
  box-shadow: {SHADOW};
}}
.glass.pill {{ border-radius: {PILL}px; }}
.glass.padded {{ padding: {PAD}px; }}  /* rows and tiles reach its edges, so their corners nest */
.glass.packed {{ box-shadow: {SHADOW_PACKED}; }}  /* small cards stacked close together */
/* the frosted screen behind a sheet (the session menu, a password prompt): only ever
   on a layer of its own that doesn't change (shared.frost, Panel.frosted) */
.scrim {{ background-color: alpha(black, {SCRIM_ALPHA}); backdrop-filter: blur({SCRIM_BLUR}px); }}

/* ── text roles ── */
.display  {{ font-size: {DISPLAY}px; font-weight: 700; }}
.headline {{ font-size: {HEADLINE}px; font-weight: 600; }}
.title    {{ font-size: {TITLE}px; font-weight: 600; }}
.value    {{ font-size: {BODY}px; }}
.meta, .sub {{ font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.small, .caption {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
.heading, .header {{ font-size: {SECONDARY}px; font-weight: 600; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.strong   {{ font-weight: 600; }}
.glyph    {{ font-size: {GLYPH}px; min-width: 22px; color: alpha(@fg, {GLYPH_ALPHA}); }}
.glyph.vacant {{ font-size: {GLYPH_VACANT}px; min-width: 0; color: alpha(@fg, {QUIET_ALPHA}); }}  /* stands in for nothing there */
/* a small, quiet glyph beside text (a lock on a network, a disclosure chevron) */
.minor    {{ font-family: {FONT_MONO}; font-size: {SECONDARY}px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
/* (label.empty: GTK gives a progress bar's empty trough the class "empty" too) */
label.empty {{ font-size: {TITLE}px; color: alpha(@fg, {TERTIARY_ALPHA}); padding: 24px; }}
.accent   {{ color: @accent; }}
.error, .danger {{ color: @red; }}
.error    {{ font-size: {SECONDARY}px; }}

.divider {{ background-color: alpha(@fg, {DIVIDER}); min-height: 1px; margin: 8px 0; }}
.divider.section {{ margin: 14px 0 12px; }}

/* ── lists: the chosen row is a soft rounded tint (never the accent) ── */
list.rows, list.rows > row {{ background: transparent; }}
list.rows > row {{
  padding: 9px 16px; margin: 1px 0; border-radius: {INNER}px; outline: none;
  transition: background-color {STATE_MS}ms ease;
}}
list.rows > row:hover    {{ background-color: alpha(@fg, {HOVER}); }}
list.rows > row:selected {{ background-color: alpha(@fg, {SELECTED}); }}

/* tooltips (the bar's): a small card in the palette, not GTK's black box; opaque, as
   nothing blurs behind a popup */
tooltip {{
  background-color: @bg; border: 1px solid alpha(@fg, {HAIRLINE_ALPHA});
  border-radius: {CONTROL}px; padding: 5px 9px; box-shadow: none;
}}
tooltip label {{ font-size: {SECONDARY}px; color: @fg; }}

scrollbar {{ background: transparent; }}
scrollbar slider {{ min-width: 3px; background-color: alpha(@fg, {SCROLLBAR_ALPHA}); border-radius: {PILL}px; }}

/* ── text fields: hero (a launcher's big borderless search) and field (filled, compact;
   search or not) ── */
entry.search-hero {{
  background: transparent; border: none; box-shadow: none; outline: none;
  font-size: 18px; min-height: 40px; padding: 0 16px; caret-color: @accent;
}}
entry.search-hero > image {{ margin-right: 6px; color: alpha(@fg, 0.7); }}
entry.search-field, entry.field {{
  background-color: alpha(@fg, {FILL});
  border: 1px solid transparent; border-radius: {CONTROL}px; box-shadow: none; outline: none;
  font-size: {BODY}px; min-height: 30px; padding: 0 10px; caret-color: @accent;
  transition: border-color {STATE_MS}ms ease, background-color {STATE_MS}ms ease;
}}
entry.search-field:focus-within, entry.field:focus-within {{
  border-color: alpha(@accent, 0.55); background-color: alpha(@fg, 0.09);
}}
entry.search-field > image, entry.field > image {{ color: alpha(@fg, 0.5); }}
entry.search-field > text {{ transform: translateY(0.5px); }}  /* same half pixel as rows.py's */
entry placeholder {{ color: alpha(@fg, {TERTIARY_ALPHA}); }}
/* a field of several lines (a message being written): a ScrolledWindow.field.multiline
   around a textview.multiline, looking as entry.field does; .placeholder is the label laid
   over it while it's empty */
scrolledwindow.field.multiline {{
  background-color: alpha(@fg, {FILL}); border: 1px solid transparent; border-radius: {CONTROL}px;
  padding: 5px 10px; transition: border-color {STATE_MS}ms ease, background-color {STATE_MS}ms ease;
}}
scrolledwindow.field.multiline:focus-within {{ border-color: alpha(@accent, 0.55); background-color: alpha(@fg, 0.09); }}
textview.multiline, textview.multiline > text {{ background: transparent; caret-color: @accent; font-size: {BODY}px; }}
.placeholder {{ color: alpha(@fg, {TERTIARY_ALPHA}); margin-left: 11px; }}
/* how many wait (unread messages): a small round count; .quiet for ones that don't call for you */
.count {{
  font-size: {CAPTION}px; font-weight: 600; min-width: 8px; min-height: 18px; padding: 0 5px;
  border-radius: {PILL}px; background-color: @fg; color: @bg;
}}
.count.quiet {{ background-color: alpha(@fg, {TRACK_ALPHA}); color: alpha(@fg, {SECONDARY_ALPHA}); }}

/* ── buttons ── */
/* bare: no chrome at all, for a button that is its contents (a tile, a cover, a row's
   part); the others build on the same reset */
button.bare, button.pill, button.primary, button.icon, button.plain, button.back {{
  background: transparent; border: none; box-shadow: none; outline: none; min-height: 0;
  transition: background-color {STATE_MS}ms ease;
}}
button.bare {{ padding: 0; min-width: 0; }}
/* pill: a small outlined choice (a tab, a filter); .active is the chosen one */
button.pill {{
  background: transparent; border: 1px solid alpha(@fg, 0.22);
  border-radius: {PILL}px; padding: 1px 10px; font-size: {CAPTION}px;
}}
button.pill label {{ font-size: {CAPTION}px; }}
button.pill:hover  {{ background: alpha(@fg, {HOVER_BARE}); }}
button.pill.active {{ background: @fg; border-color: @fg; }}
button.pill.active label {{ color: @bg; }}
/* pill.large: a row of actions as pills, each a glyph, a word and maybe a keycap (the lens
   sheet's Lens / Search / Copy text ...) */
button.pill.large {{ padding: 5px 12px; }}
button.pill.large label {{ font-size: {BODY}px; }}
button.pill:disabled {{ opacity: 0.35; }}
/* the two that decide something now (a call: answer it, end it): filled, the accent for
   yes and red for no */
button.pill.go   {{ background: @accent; border-color: @accent; }}
button.pill.stop {{ background: @red; border-color: @red; }}
button.pill.go label, button.pill.stop label {{ color: @bg; font-weight: 600; }}
button.pill.go:hover   {{ background: shade(@accent, 1.08); }}
button.pill.stop:hover {{ background: shade(@red, 1.08); }}
/* primary: the one action a sheet is for (Join, Connect) */
button.primary {{ background: @accent; border-radius: {CONTROL}px; min-height: 30px; padding: 0 14px; }}
button.primary label {{ color: @bg; font-weight: 600; }}
button.primary:hover {{ background: shade(@accent, 1.08); }}
button.primary:disabled {{ opacity: 0.45; }}
/* icon: a small square glyph button inside a row */
button.icon {{ background: transparent; border-radius: {SMALL}px; min-width: 24px; min-height: 24px; padding: 0; }}
button.icon > label {{ font-family: {FONT_MONO}; font-size: {SECONDARY}px; color: alpha(@fg, 0.55); }}
button.icon:hover {{ background-color: alpha(@fg, {HOVER_BARE}); }}
/* plain: text that acts, no chrome until hovered */
button.plain {{ background: transparent; border-radius: {CONTROL}px; padding: 4px 8px; }}
button.plain:hover, button.back:hover {{ background-color: alpha(@fg, {HOVER_BARE}); }}
button.plain:active, button.back:active {{ background-color: alpha(@fg, {SELECTED}); }}
button.plain.filled {{ background-color: alpha(@fg, {FILL}); }}  /* a quiet secondary action (Cancel) */
/* a menu of choices beside what they are for (menu.py) */
popover.menu > contents {{
  background-color: @bg; border-radius: {CONTROL + 4}px; padding: 5px; min-width: 170px;
  border: 1px solid alpha(@fg, {DIVIDER}); box-shadow: 0 8px 24px alpha(black, 0.35);
}}
popover.menu button.item {{ padding: 6px 10px; border-radius: {CONTROL - 2}px; }}
popover.menu button.item label {{ font-size: {BODY}px; }}
popover.menu button.item.danger label {{ color: @red; }}
/* (glyph, name, detail): the glyph in a column of its own, the detail quiet, at the end */
popover.menu button.item label.lead {{ min-width: 18px; margin-right: 8px; font-size: {SECONDARY + 1}px;
  color: alpha(@fg, {SECONDARY_ALPHA}); }}
popover.menu button.item label.detail {{ margin-left: 12px; font-size: {SECONDARY}px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
popover.menu separator {{ margin: 4px 6px; background-color: alpha(@fg, {DIVIDER}); min-height: 1px; }}
popover.menu button:focus-visible {{ background-color: alpha(@fg, {SELECTED}); }}  /* where the arrow keys are */
/* what a menu's choices are for ("Delete this message?"), and its lists' headings (msginfo) */
popover.menu .menu-heading {{ padding: 4px 10px; }}  /* (a .heading too: its look) */
button.plain.filled:hover {{ background-color: alpha(@fg, {FILL + HOVER}); }}

/* a tile: a soft square that fills solid when it's the one chosen (button.tile:checked,
   or .tile.chosen on a box inside a button) */
.tile, button.tile {{
  background: alpha(@fg, {HOVER}); border: none; box-shadow: none; outline: none;
  border-radius: {INNER}px; transition: background-color {STATE_MS}ms ease;
}}
button.tile:hover, button:hover .tile {{ background: alpha(@fg, {HOVER + HOVER}); }}
button.tile .glyph, .tile .glyph {{ color: @fg; }}  /* full strength on a tile, not .glyph's dimmed */
button.tile:checked, .tile.chosen {{ background: @fg; }}
button.tile:checked label, .tile.chosen label {{ color: @bg; }}

/* ── controls ── */
scale {{ padding: 6px 2px 0; outline: none; }}
scale trough    {{ background: alpha(@fg, {TRACK_ALPHA}); min-height: 4px; border-radius: {PILL}px; border: none; }}
scale highlight {{ background: @fg; border-radius: {PILL}px; border: none; margin: 0; min-height: 4px; }}
scale slider {{
  background: @fg; border: none; box-shadow: none; outline: none;
  min-width: 16px; min-height: 16px; margin: -7px; border-radius: {PILL}px;
}}
scale marks label {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
scale indicator   {{ background: alpha(@fg, 0.3); min-width: 1px; min-height: 4px; }}

/* a switch: the accent track means on; the knob is white and lifted, like a real one */
switch {{ background: alpha(@fg, 0.2); border: none; border-radius: {PILL}px; box-shadow: none; outline: none; margin: 0; }}
switch:checked  {{ background: @accent; }}
switch:disabled {{ opacity: 0.5; }}
switch slider {{
  background: white; border: none; border-radius: {PILL}px; margin: 2px;
  box-shadow: 0 1px 2px alpha(black, 0.35); min-width: 18px; min-height: 18px;
}}
switch image {{ color: transparent; }}
""" + ROWS


class Theme:
    """One provider for colors + BASE, re-read when mars-theme rewrites colors.css."""

    def __init__(self):
        self.provider = Gtk.CssProvider()
        self.mtime = -1.0

    def install(self) -> None:
        self.reload()
        Gtk.StyleContext.add_provider_for_display(
            Gdk.Display.get_default(), self.provider, Gtk.STYLE_PROVIDER_PRIORITY_USER)

    def reload(self) -> bool:
        """Load the colors if they changed since last time (a stat: cheap enough to call on
        every open). True if they did."""
        try:
            mtime = os.stat(COLORS_CSS).st_mtime
        except OSError:
            mtime = 0.0
        if mtime == self.mtime:
            return False
        self.mtime = mtime
        try:
            colors = COLORS_CSS.read_text()
        except OSError:
            colors = ""
        self.provider.load_from_string(FALLBACK + colors + BASE)
        return True

    def color(self, name: str) -> Gdk.RGBA:
        """A theme color by name (for drawing with cairo)."""
        text = FALLBACK
        try:
            text += COLORS_CSS.read_text()
        except OSError:
            pass
        value = None
        for part in text.replace("\n", ";").split(";"):
            words = part.split()
            if len(words) == 3 and words[0] == "@define-color" and words[1] == name:
                value = words[2]  # the last definition wins, as in CSS
        rgba = Gdk.RGBA()
        rgba.parse(value or "#ffffff")
        return rgba
