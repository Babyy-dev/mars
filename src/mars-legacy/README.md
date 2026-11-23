# mars-legacy

One resident GTK process that the bar and every mars panel live in, so a panel opens in a
frame or two instead of the 400-800 ms of a cold Python + GTK start.

It is the fallback shell: src/mars-shell (Rust + Qt) is the live one, and SUPER+SHIFT+L
(`mars-shell-switch`) swaps between the two.

It runs as a systemd user service, `mars-legacy.service` (mars/.config/systemd/user): a
crash restarts it, and so does a hung main loop (the host tells systemd's watchdog it's
alive from the loop). After four failures in a minute it stays down until it's started
again (setup.sh does). Its output is in `journalctl --user -u mars-legacy`.

## Layout

```
mars_shell/
  host.py        the process: socket, panel registry (PANELS), memory trimming, the
                 systemd watchdog
  panel.py       Panel, the base class: build / on_show / on_hide / on_key
  css.py         scopes a panel's CSS to its own window
  shared/        the design system: everything two panels would otherwise both write
    tokens.py    the numbers: type sizes, radii, glass, fills (CSS and cairo read these)
    theme.py     the shared CSS, built from tokens: glass, text roles, rows, fields,
                 buttons, tiles, sliders, switches
    spring.py    springs and the named feels (ENTER, LEAVE, POP, ...), no GTK
    motion.py    Presence (a panel's way in and out), Ticker (the one frame loop), Nudge
                 (a child shifted/scaled/turned on springs), press(), Glide, Grow (a list
                 whose height springs to its rows), and the rules
    rows.py      settings-style groups of rows (Group, Row), badges, Pages (sub-pages)
    spinner.py   the "working on it" arc (use it, not Gtk.Spinner: see its docstring)
                 and GlyphSpinner, a glyph stepping through frames (Claude's working mark)
    marquee.py   one line of text that scrolls through itself when it's too long (the
                 bar's song title)
    loader.py    the "this takes a while" dots, ending in a check or a "!" (the setup sheet)
    elastic.py   elastic(scroller): a list stretches at its ends and springs back (GTK's overshoot is hidden)
    swipe.py     Swipe(card, on_away): swiped sideways (touchpad, drag) it flies off and is
                 gone, or springs back; collapse=True closes its room in a list
    detach.py    Detach(panel, root): a popover() card dragged off the bar stays on screen
                 where it's left (only it takes clicks; its bottom edge stays put) until closed
    frost.py     Frost(app): the frosted screen under a sheet, on a layer of its own that's
                 drawn once (Panel.frosted turns it on; the lightbox uses it too)
    window.py    layer-shell windows, popover() (the usual card under the bar),
                 click-outside, the bar's height; app_window(), a normal window (the
                 Dictation window: something used a while, moved and closed like an app)
    audio.py     the host's one WirePlumber client (Sound panel, OSD keys), no GTK;
                 audio_endpoints.py names its nodes for people
    hypr.py      Hyprland's sockets: queries, dispatches, Lua (eval), its events (the bar, the
                 launcher), no GTK
    spawn.py     starting programs (apps in their own scope, through uwsm-app), copying
    frecency.py  how often and lately something was used (the launcher's apps)
    avatar.py    Avatar: a person's round picture, or their initials when there is none (the inbox)
    menu.py      a few choices beside what they are for, on a right click or a long press
    apps.py      which installed app a window is, from its class (the launcher, the
                 Dictation window's history)
    glyphs.py    the status glyphs the bar and the launcher both show (Wi-Fi, Bluetooth, ...)
  panels/
    session.py   one file when a panel is small (also clipboard, setup)
    power/       a package when it isn't: __init__.py (what it is), __main__.py (its
                 command line), panel.py (the GTK part), and modules for the rest
                 (also bar, calendar, launcher, emoji, osd, media, wifi, bluetooth, sound,
                 vpn, notifications, polkit, claude, inbox)
```

`bin/mars-<name>` is a few lines of shell: no arguments toggles the panel
(`mars-shell toggle <name>`), anything else runs the panel's command line
(`mars-shell cli <name> ARGS`, i.e. `python3 -m mars_shell.panels.<name>`, without GTK),
which is what systemd units call.

`dev/` is for trying a panel out of your way: `dev/dev up` puts a private host on a headless
output (no keyboard on any layer, and its window may never take focus, so neither can take
your typing), `dev/dev send open inbox`
talks to it, `dev/dev shot` pictures it, `dev/dev down` takes it all away; `dev/fake_inbox.py`
is a stand-in inbox daemon with made-up chats, for every state of the inbox without an account.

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

The look and the behavior are defined once, in `shared/`. A panel's own CSS adds only
what is truly its own (a chart's colors, a tile's size). If two panels would write the
same rule, it goes into `shared/` first and both use it. A value in a panel that equals a
token is written as the token; a new kind of thing becomes a token or a class, never a
one-off. When one panel needs something new (a lighter shadow, a pressed button), add
it to `shared/` as a variant and let the panel opt in.

- **Material:** every floating surface is `.glass`: @bg at 85%, 20 px blur, a 1 px
  hairline, one soft shadow. Nothing is see-through enough to make text hard to read.
  `.glass.packed` is the lighter shadow for small cards stacked close (toasts).
  `.glass.padded` is the usual 10 px padding. A normal window (`app_window()`) isn't
  glass: it's `.app`, an opaque @bg ground under the same groups and rows, and Hyprland
  draws its edge, shadow and blur (windows.lua floats it by its title).
  A sheet over the whole screen sets
  `frosted = True` (shared/frost.py): the frosted backdrop goes on a layer of its own,
  because GTK re-blurs a blur under every pixel that changes on it (a card springing in
  on a full-screen `.scrim` made half the frames late). Never animate over a `.scrim`.
  Shadows are tokens (SHADOW, SHADOW_PACKED, SHADOW_ART), and
  the room a card leaves for one comes from SHADOW_ROOM / SHADOW_PACKED_ROOM.
- **Corners nest:** a card is 24 px; what sits near its corner is 24 minus the gap
  (rows, groups, tiles: 14 px inside a 10 px padding); fields and buttons 10, icon
  buttons and thumbnails 6; pills are round. Nothing else (no 34 px sheets).
- **Type:** Geist for text and numbers (`.num` turns on tabular figures), GeistMono for
  glyphs and code. Sizes 11 caption, 12 secondary, 13 body, 14 title, 16 headline, 26
  display; glyphs 16, 30 for one standing in for an empty list (`.glyph.vacant`), and
  `.minor` for a small quiet one beside text. Nothing else (no 10 px). Section headers
  are Title Case, 12 px semibold, secondary color.
- **Color:** selection and focus are a soft tint of @fg. @accent means "on" (switches,
  checks, a connected badge, a primary button, the caret). @orange means "waiting on you" (a Claude
  session asking). Claude's working mark in the Claude panel is its own #D97757, as
  Claude Code draws it. The tints are tokens: HOVER
  (added to a resting fill), HOVER_BARE (a bare control), FILL, SELECTED (chosen, or
  pressed), TRACK_ALPHA (a level's empty part), QUIET_ALPHA (disabled, vacant).
- **Motion:** only `shared/motion.py`: springs with named feels (spring.py; never raw
  stiffness numbers) and Presence for a panel's way in and out. Anything that moves runs
  on a `Ticker` (never a panel's own `add_tick_callback` loop); `Nudge` shifts, scales or
  turns a widget, `press()` makes a button sink, `Glide` scrolls something into view,
  `Grow` springs a list's height to its rows, `Swipe` (swipe.py) lets a card be swiped away.
  A jumpy input (a mic level) is followed by an `Envelope` (spring.py: rises fast, falls
  slow; feels VOICE and AURA), not by a spring.
  CSS transitions are for state only (a tint, a color), STATE_MS long; never for
  movement (no `transition: transform`), and no CSS keyframes or bezier curves. GTK's
  own slides (Stack pages, Revealers) all last SLIDE_MS. Hyprland fades the panel's
  layer so the compositor's blur fades with it (windows.lua); a panel that leaves
  that way waits LAYER_FADE_MS.
- **Components:** use the shared pieces before writing new CSS: classes `glass`,
  `padded`, `packed`, `scrim`, `title`, `meta`, `heading`, `num`, `minor`,
  `divider`, `rows`, `search-hero`, `search-field`, `field` (`.multiline`: a ScrolledWindow around a TextView, with a `.placeholder` over it), `bare` (a button with no
  chrome: never write the reset in a panel), `pill` (`.large` for a row of actions; `.go` and `.stop`: the two that decide now, a call answered or ended), `count` (how many wait: unread messages; `.quiet` for muted ones), `primary`, `icon`, `plain`
  (`.filled` for a quiet Cancel), `back`, `tile`, `badge` (`button.badge` is a round
  toggle; `.alert` red, `.attention` orange: something waiting on you), `ask`; and `popover()` (the card under the bar), Group/Row (a lead glyph, or an app's icon: `icon=`), Pages. A widget that paints
  its own contents draws theme icons through `SymbolicIcons` (shared/icons.py).
