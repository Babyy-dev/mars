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
                     FONT_TEXT, GLASS_ALPHA, HAIRLINE_ALPHA, HEADLINE, HOVER, INNER, PILL,
                     SECONDARY, SECONDARY_ALPHA, SELECTED, SHADOW, SMALL, TERTIARY_ALPHA, TITLE)

COLORS_CSS = Path.home() / ".config/mars/theme/colors.css"
FALLBACK = ("@define-color bg #2E3440; @define-color fg #D8DEE9; @define-color accent #88C0D0;"
            "@define-color green #A3BE8C; @define-color red #BF616A; @define-color yellow #EBCB8B;")

BASE = f"""
window {{ background: transparent; font-size: {BODY}px; }}  /* sizes inherit from here */
* {{ font-family: {FONT_TEXT}; color: @fg; }}
.glyph, .mono {{ font-family: {FONT_MONO}; }}
.num {{ font-feature-settings: "tnum"; }}  /* figures of one width: a changing number holds still */
scrolledwindow, viewport {{ background: transparent; }}
/* GTK's overshoot (a dark band and a glow at a list's end) is gone: elastic.py stretches instead */
scrolledwindow > overshoot.top, scrolledwindow > overshoot.bottom,
scrolledwindow > overshoot.left, scrolledwindow > overshoot.right {{ background: none; }}

/* ── glass: every floating surface ──
   Opaque enough to read on any wallpaper, blurred behind (the compositor's, through
   backdrop-filter), a hairline edge and one soft shadow (it needs ~20px of margin). */
.glass {{
  background-color: alpha(@bg, {GLASS_ALPHA});
  backdrop-filter: blur({BLUR}px);
  border: 1px solid alpha(@fg, {HAIRLINE_ALPHA});
  border-radius: {CARD}px;
  box-shadow: {SHADOW};
}}
.glass.pill {{ border-radius: {PILL}px; }}

/* ── text roles ── */
.display  {{ font-size: {DISPLAY}px; font-weight: 700; }}
.headline {{ font-size: {HEADLINE}px; font-weight: 600; }}
.title    {{ font-size: {TITLE}px; font-weight: 600; }}
.value    {{ font-size: {BODY}px; }}
.meta, .sub {{ font-size: {SECONDARY}px; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.small, .caption {{ font-size: {CAPTION}px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
.heading, .header {{ font-size: {SECONDARY}px; font-weight: 600; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.strong   {{ font-weight: 600; }}
.glyph    {{ font-size: 16px; min-width: 22px; color: alpha(@fg, 0.65); }}
.empty    {{ font-size: {TITLE}px; color: alpha(@fg, {TERTIARY_ALPHA}); padding: 24px; }}
.accent   {{ color: @accent; }}
.error, .danger {{ color: @red; }}
.error    {{ font-size: {SECONDARY}px; }}

.divider {{ background-color: alpha(@fg, {DIVIDER}); min-height: 1px; margin: 8px 0; }}
.divider.section {{ margin: 14px 0 12px; }}

/* ── lists: the chosen row is a soft rounded tint (never the accent) ── */
list.rows, list.rows > row {{ background: transparent; }}
list.rows > row {{
  padding: 9px 16px; margin: 1px 0; border-radius: {INNER}px; outline: none;
  transition: background-color 150ms ease;
}}
list.rows > row:hover    {{ background-color: alpha(@fg, {HOVER}); }}
list.rows > row:selected {{ background-color: alpha(@fg, {SELECTED}); }}

scrollbar {{ background: transparent; }}
scrollbar slider {{ min-width: 3px; background-color: alpha(@fg, 0.35); border-radius: {PILL}px; }}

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
  transition: border-color 150ms ease, background-color 150ms ease;
}}
entry.search-field:focus-within, entry.field:focus-within {{
  border-color: alpha(@accent, 0.55); background-color: alpha(@fg, 0.09);
}}
entry.search-field > image, entry.field > image {{ color: alpha(@fg, 0.5); }}
entry.search-field > text {{ transform: translateY(0.5px); }}  /* same half pixel as rows.py's */
entry placeholder {{ color: alpha(@fg, {TERTIARY_ALPHA}); }}

/* ── buttons ── */
button.pill, button.primary, button.icon, button.plain {{
  border: none; box-shadow: none; outline: none; min-height: 0;
  transition: background-color 150ms ease;
}}
/* pill: a small outlined choice (a tab, a filter); .active is the chosen one */
button.pill {{
  background: transparent; border: 1px solid alpha(@fg, 0.22);
  border-radius: {PILL}px; padding: 1px 10px; font-size: {CAPTION}px;
}}
button.pill label {{ font-size: {CAPTION}px; }}
button.pill:hover  {{ background: alpha(@fg, 0.08); }}
button.pill.active {{ background: @fg; border-color: @fg; }}
button.pill.active label {{ color: @bg; }}
/* primary: the one action a sheet is for (Join, Connect) */
button.primary {{ background: @accent; border-radius: {CONTROL}px; min-height: 30px; padding: 0 14px; }}
button.primary label {{ color: @bg; font-weight: 600; }}
button.primary:hover {{ background: shade(@accent, 1.08); }}
button.primary:disabled {{ opacity: 0.45; }}
/* icon: a small square glyph button inside a row */
button.icon {{ background: transparent; border-radius: {SMALL}px; min-width: 24px; min-height: 24px; padding: 0; }}
button.icon label {{ font-family: {FONT_MONO}; font-size: {SECONDARY}px; color: alpha(@fg, 0.55); }}
button.icon:hover {{ background-color: alpha(@fg, 0.10); }}
/* plain: text that acts, no chrome until hovered */
button.plain {{ background: transparent; border-radius: {CONTROL}px; padding: 4px 8px; }}
button.plain:hover {{ background-color: alpha(@fg, 0.08); }}

/* a tile: a soft square that fills solid when it's the one chosen (button.tile:checked,
   or .tile.chosen on a box inside a button) */
.tile, button.tile {{
  background: alpha(@fg, {HOVER}); border: none; box-shadow: none; outline: none;
  border-radius: {INNER}px; transition: background-color 150ms ease;
}}
button.tile:hover, button:hover .tile {{ background: alpha(@fg, 0.10); }}
button.tile:checked, .tile.chosen {{ background: @fg; }}
button.tile:checked label, .tile.chosen label {{ color: @bg; }}

/* ── controls ── */
scale {{ padding: 6px 2px 0; outline: none; }}
scale trough    {{ background: alpha(@fg, 0.15); min-height: 4px; border-radius: {PILL}px; border: none; }}
scale highlight {{ background: @fg; border-radius: {PILL}px; border: none; margin: 0; min-height: 4px; }}
scale slider {{
  background: @fg; border: none; box-shadow: none; outline: none;
  min-width: 16px; min-height: 16px; margin: -7px; border-radius: {PILL}px;
}}
scale marks label {{ font-size: 10px; color: alpha(@fg, {TERTIARY_ALPHA}); }}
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
