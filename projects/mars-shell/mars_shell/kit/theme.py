"""Colors and the look every panel shares.

colors.css (rendered by mars-theme) defines @bg, @fg, @accent and the rest; the fallback
covers a machine where mars-theme hasn't run yet. BASE is unscoped: every window in
mars-shell is ours, so it styles them all, and each panel's own CSS (scoped, css.py)
builds on it.
"""

import os
from pathlib import Path

from gi.repository import Gdk, Gtk

COLORS_CSS = Path.home() / ".config/mars/theme/colors.css"
FALLBACK = ("@define-color bg #2E3440; @define-color fg #D8DEE9; @define-color accent #88C0D0;"
            "@define-color green #A3BE8C; @define-color red #BF616A; @define-color yellow #EBCB8B;")

FONT = "'GeistMono Nerd Font', monospace"

BASE = f"""
window {{ background: transparent; }}
* {{ font-family: {FONT}; color: @fg; }}

/* ── glass: every panel's card ──
   A hairline edge and a soft drop shadow, so the card reads as lifted off what's behind
   it rather than outlined. backdrop-filter hands the blur to the compositor (GTK 4.24,
   ext-background-effect). The shadow needs room: leave ~20px around a card. */
.glass {{
  background-color: alpha(@bg, 0.85);
  backdrop-filter: blur(20px);
  border: 1px solid alpha(@fg, 0.16);
  border-radius: 24px;
  box-shadow: 0 12px 36px alpha(black, 0.45), 0 2px 6px alpha(black, 0.25);
}}
.glass.sheet {{ border-radius: 34px; }}  /* a large launcher-like sheet (clipboard, anyrun) */

/* ── text roles ── */
.title   {{ font-size: 14px; }}
.value   {{ font-size: 13px; }}
.meta, .heading, .small {{ font-size: 11px; }}
.meta    {{ color: alpha(@fg, 0.55); }}
.heading {{ color: alpha(@fg, 0.55); letter-spacing: 1px; }}
.glyph   {{ font-size: 16px; min-width: 22px; color: alpha(@fg, 0.65); }}
.empty   {{ font-size: 14px; color: alpha(@fg, 0.5); padding: 24px; }}
.error   {{ font-size: 11px; color: @red; }}

.divider {{ background-color: alpha(@fg, 0.12); min-height: 1px; margin: 8px 0; }}
.divider.section {{ margin: 14px 0 12px; }}

/* ── lists: rows highlight as a soft rounded fill ── */
list.rows, list.rows > row {{ background: transparent; }}
list.rows > row {{
  padding: 9px 16px; margin: 1px 0; border-radius: 14px; outline: none;
  transition: background-color 150ms ease;
}}
list.rows > row:hover    {{ background-color: alpha(@fg, 0.05); }}
list.rows > row:selected {{ background-color: alpha(@fg, 0.12); }}

scrollbar {{ background: transparent; }}
scrollbar slider {{ min-width: 3px; background-color: alpha(@fg, 0.35); border-radius: 99px; }}

/* ── search: hero (a launcher's big borderless field) and field (compact, filled) ── */
entry.search-hero {{
  background: transparent; border: none; box-shadow: none; outline: none;
  font-size: 18px; min-height: 40px; padding: 0 16px; caret-color: @accent;
}}
entry.search-hero > image {{ margin-right: 6px; color: alpha(@fg, 0.7); }}
entry.search-field {{
  background-color: alpha(@fg, 0.07);
  border: 1px solid transparent; border-radius: 10px; box-shadow: none; outline: none;
  font-size: 14px; min-height: 32px; padding: 0 10px; caret-color: @accent;
  transition: border-color 150ms ease, background-color 150ms ease;
}}
entry.search-field:focus-within {{ border-color: alpha(@accent, 0.55); background-color: alpha(@fg, 0.09); }}
entry.search-field > image {{ color: alpha(@fg, 0.5); }}
entry.search-hero placeholder, entry.search-field placeholder {{ color: alpha(@fg, 0.45); }}

/* ── buttons ── */
button.pill {{
  background: transparent; border: 1px solid alpha(@fg, 0.22); box-shadow: none; outline: none;
  border-radius: 99px; padding: 1px 10px; min-height: 0; font-size: 11px;
  transition: background-color 150ms ease;
}}
button.pill:hover  {{ background: alpha(@fg, 0.08); }}
button.pill.active {{ background: @fg; border-color: @fg; }}
button.pill.active label {{ color: @bg; }}

/* a tile: a soft square that fills solid when it's the one chosen (button.tile:checked,
   or .tile.chosen on a box inside a button) */
.tile, button.tile {{
  background: alpha(@fg, 0.05); border: none; box-shadow: none; outline: none;
  border-radius: 16px; transition: background-color 150ms ease;
}}
button.tile:hover, button:hover .tile {{ background: alpha(@fg, 0.10); }}
button.tile:checked, .tile.chosen {{ background: @fg; }}
button.tile:checked label, .tile.chosen label {{ color: @bg; }}

/* ── controls ── */
scale {{ padding: 6px 2px 0; outline: none; }}
scale trough    {{ background: alpha(@fg, 0.15); min-height: 4px; border-radius: 99px; border: none; }}
scale highlight {{ background: @fg; border-radius: 99px; border: none; margin: 0; min-height: 4px; }}
scale slider {{
  background: @fg; border: none; box-shadow: none; outline: none;
  min-width: 16px; min-height: 16px; margin: -7px; border-radius: 99px;
}}
scale marks label {{ font-size: 10px; color: alpha(@fg, 0.45); }}
scale indicator   {{ background: alpha(@fg, 0.3); min-width: 1px; min-height: 4px; }}

switch {{ background: alpha(@fg, 0.15); border: none; border-radius: 99px; box-shadow: none; outline: none; }}
switch:checked {{ background: @accent; }}
switch slider  {{ background: @fg; border: none; border-radius: 99px; box-shadow: none; min-width: 18px; min-height: 18px; }}
switch image   {{ color: transparent; }}
"""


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
