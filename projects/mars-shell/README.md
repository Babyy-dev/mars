# mars-shell

One resident GTK process that every mars panel lives in, so a panel opens in a frame or
two instead of the 400-800 ms of a cold Python + GTK start. PLAN.md has the phases and
the measurements.

## Layout

```
mars_shell/
  host.py        the process: socket, panel registry (PANELS), memory trimming
  panel.py       Panel, the base class: build / on_show / on_hide / on_key
  css.py         scopes a panel's CSS to its own window
  shared/        the design system: everything two panels would otherwise both write
    tokens.py    the numbers: type sizes, radii, glass, fills (CSS and cairo read these)
    theme.py     the shared CSS, built from tokens: glass, text roles, rows, fields,
                 buttons, tiles, sliders, switches
    spring.py    springs and the named feels (ENTER, LEAVE, POP, ...), no GTK
    motion.py    Presence (a panel's way in and out), and the rules
    rows.py      settings-style groups of rows (Group, Row)
    spinner.py   the "working on it" arc (use it, not Gtk.Spinner: see its docstring)
    elastic.py   elastic(scroller): a list stretches at its ends and springs back (GTK's overshoot is hidden)
    window.py    layer-shell windows, click-outside, the bar's height
    audio.py     the host's one WirePlumber client (Sound panel, OSD keys), no GTK;
                 audio_endpoints.py names its nodes for people
  panels/
    session.py   one file when a panel is small (also clipboard)
    power/       a package when it isn't: __init__.py (what it is), __main__.py (its
                 command line), panel.py (the GTK part), and modules for the rest
                 (also emoji, osd, media, wifi, bluetooth, sound, vpn,
                 notifications, polkit)
```

`bin/mars-<name>` is a few lines of shell: no arguments toggles the panel
(`mars-shell toggle <name>`), anything else runs the panel's command line
(`mars-shell cli <name> ARGS`, i.e. `python3 -m mars_shell.panels.<name>`, without GTK),
which is what systemd units and waybar call.

Rules for a panel:

- No file over ~500 lines. Split by what the code is about (system/data, daemon, bar
  feed, panel), not by size.
- Only `panel.py` (or the panel's own file) imports GTK. A daemon or a bar feed must
  start without it.
- A panel split into mixins (emoji's Grid, vpn's lists) must not reuse the Panel base's
  method names (show, hide, toggle, build, unload, on_*): a mixin's `toggle(key)` silently
  replaces Panel.toggle, and the host's toggle breaks.
- Register it in `host.PANELS` as `"mars_shell.panels.<name>...:<Class>"`.

## Design rules

The look is defined once, in `shared/`. A panel's own CSS adds only what is truly its
own (a chart's colors, a tile's size). If two panels would write the same rule, it goes
into `shared/theme.py`.

- **Material:** every floating surface is `.glass`: @bg at 85%, 20 px blur, a 1 px
  hairline, one soft shadow. Nothing is see-through enough to make text hard to read.
- **Corners nest:** a card is 24 px; what sits near its corner is 24 minus the gap
  (rows, groups, tiles: 14 px inside a 10 px padding); fields and buttons 10, icon
  buttons and thumbnails 6; pills are round. Nothing else (no 34 px sheets).
- **Type:** Geist for text and numbers (`.num` turns on tabular figures), GeistMono for
  glyphs and code. Sizes 11 caption, 12 secondary, 13 body, 14 title, 16 headline, 26
  display. Section headers are Title Case, 12 px semibold, secondary color.
- **Color:** selection and focus are a soft tint of @fg. @accent means "on" (switches,
  checks, a connected badge, a primary button, the caret).
- **Motion:** only `shared/motion.py`: springs with named feels and Presence for a
  panel's way in and out. No per-panel CSS keyframes, and no overshooting bezier curves.
  Hyprland fades the panel's layer so the compositor's blur fades with it (windows.lua).
- **Components:** use the shared classes (`glass`, `title`, `meta`, `heading`, `num`,
  `divider`, `rows`, `search-hero`, `search-field`, `field`, `pill`, `primary`, `icon`,
  `plain`, `tile`, Group/Row) before writing new CSS.
