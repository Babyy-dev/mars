# src/design

Painted items and the singletons QML styles itself with.

## Parts

- `Clawd` (clawd.cpp): the pixel crab. The grid and box (47 x 38) are
  the mascot's own SVG coordinates. It moves only by stepping through poses on timers, a frame
  at a time like pixel art; nothing runs between steps or off screen. The bar's (`lively`
  false): a blink every 10-16 s, a leg shuffle every 6-9 s while working. The panel's: blinks
  and glances, walks while working, lifts a claw when a session needs you, snores while
  sleeping. `hop()` = a session finished, `wave()` = one asks you. `mode` is one of `quiet`,
  `working`, `needs`, `sleeping`. Antialiasing is on although it is pixel art: at scale 1.6 the
  cell edges fall between device pixels.
- `OsdIcon` (osdicon.cpp): the OSD pill's icon, 22 px. Paths copy
  cairo's: `cairoArc` reproduces cairo_arc (radians, clockwise on screen, a line to the start
  when the path has a current point). The slash cuts a gap through the icon, so everything is
  drawn into a layer of its own first.
- `Arc`: the spinner's stroke. It starts at 3 o'clock and runs clockwise on a y-down canvas.
- `Theme`: the colour roles from core's `theme` topic (colors.css as mars-theme renders it), and
  the colour functions: `alpha()`, `shade()` (gtk_hsla_shade: HLS, lightness and
  saturation scaled and clamped), `mix()`. An unknown role is white. Before core's first snapshot the process reads colors.css itself, so a
  window that opens before core answers (Settings is its own process) starts in the current
  scheme instead of blending over from the shipped palette, which stands in only when the file
  is missing. `#rrggbbaa` is CSS order; QColor's own parser would
  read it as `#aarrggbb`, hence the hand parser.
- `IconTheme` / `image://icon/NAME`: icons found as GTK finds them (Gtk.IconTheme): the theme
  named by `gtk-icon-theme-name` in gtk-4.0/settings.ini, Adwaita when unset, then hicolor.
  NAME is an icon name or an absolute path. `first()` walks core's `icons: [...]` for the first one the theme has. Symbolic icons come as their shape; Icon.qml tints them.
- `image://blurhash/HASH`: a BlurHash decoded at 32 px on its long side, in the requested
  size's aspect (the item's own, through `sourceSize`); the item stretches it. HASH is
  percent-encoded: the base-83 digits include `#`, `?` and `%`.
- `Clock`: `minute` changes 30 ms after each minute turns; QML passes it to `format()` only as a binding dependency. The timer is a
  CLOCK_REALTIME timerfd with TFD_TIMER_CANCEL_ON_SET: it fires on time after a suspend and
  after a clock or zone change, so no resume signal is needed. `minuteChanged` fires on every wake, because a zone change keeps
  the minute but not the text. `day` (local days since the epoch) changes only when the date
  turns; date words that say Today/Yesterday read it, so they stay right across midnight.
- `Coast`: kinetic scrolling for a touchpad; the numbers and why are in
  qml/design/CONTEXT.md, "Elastic and gestures". It ticks on the window's frame clock.
- `TipWindow`: Tip's popup window. QtWayland reads a popup's placement from the window's
  `_q_waylandPopupAnchorRect`, `_q_waylandPopupAnchor`, `_q_waylandPopupGravity`,
  `_q_waylandPopupOffset` and `_q_waylandPopupConstraintAdjustment` properties when the popup is
  created (each show), and LayerShellQt hangs it on a layer surface with get_popup.
  Its platform window exists only while `shown` (hidden means `destroy()`, not `hide()`).
  QtWayland 6.12 keeps a hidden window's wl_surface and EGL window, and a size set while hidden
  (the next tip's words) reaches the EGL window only at the first frame after the next show:
  Mesa still hands that frame a buffer of the old size, and a tip draws one frame, so a longer
  tip showed stretched and clipped and a shorter one shrunk, until something redrew it. A fresh
  window starts at the right size; its first frames still step through the screen's whole
  scale before the fractional one arrives, each drawn whole.
- `InkStroke` (inkstroke.cpp, softstrip.cpp): the lens's drawn loop: two
  wide blurred strokes (12 px accent at 0.75, the last quarter 30 px bright at 0.6, blur 10, sigma 5)
  under a tapered one (5 + 11 t^1.6 px, accent to bright on t²). Here each is one triangle strip
  with vertex colours: the blur is lanes across the stroke (0, 0.5 at the edge, erf of the half
  width over sigma in the middle), round caps are fans with the same lanes, joins are mitred
  (a turn sharper than ~75° falls back to the segment's own normal).

- `RowLines`: a topic's `RowModel` cut into lines of `across` rows (`lineRows`, `firstRow`), for a
  ListView whose delegate is a line of side-by-side rows of their own heights, which a GridView's
  fixed cells can't give. A row update changes only its line's data; inserts and removes change
  the lines from there on and add or drop lines at the end, so the view never resets for them
  (a reset rebuilds every delegate). Only `across` or a source reset resets it.

## CoffeeCup

The Stay Awake cup. It is drawn on the icon font's
24-unit grid with the font's own outlined-cup shape, so it has the weight and size of the glyphs
beside it (a thin stroked cup looked out of place in the bar); the coffee fills the inside to the
battery level, with no charging mark (a bolt beside the cup is noise). `size` is the pixels of the 24-unit square: the bar's glyphs at 12 px fill about
13. `steaming` adds two wavy wisps and the room they take above the cup. The
steam steps through four poses, a bend climbing a quarter wave each 333 ms, and nothing runs
between steps. The steps run only while `steaming` and `OnScreen.shown`: a still cup in the bar (no wake-ups while the screen rests), steam only in the
Power panel.

## Theme changes blend

A new palette from core's `theme` topic is not swapped in: `Theme` mixes every role from the old
colours to the new on one GLIDE spring, stepped by one 8 ms timer that emits `changed()`, so
every window of the process (the shell's panels too) blends at once with no animation of its own.

## PixelSnap

An item drawn through `layer.enabled` is a texture sampled nearest, 1:1 with device pixels.
When its left or top edge lands exactly half a device pixel off the grid (scale 1.6 makes that
common: the bar's title sat at device x 346.5), every pixel centre falls on a texel border and
rounding picks texels unevenly: doubled and dropped columns. Plain text never shows it, since
glyphs snap. `PixelSnap.active` on the layered item moves it by the leftover fraction through
a transform (layout untouched), checked each drawn frame and after each swap, so it follows
moves of its parents and costs nothing while nothing draws. `layer.smooth` was the other
answer and blurred the text. An item with its own `transform` list or a scale doesn't use it.

## OnScreen

`visible` and `Window.visible` stay true for a window on a Hyprland workspace that isn't shown,
so a loop gated on them kept running there: a GIF in the explorer's preview cost ~1% CPU and
~17 wake-ups a second with nothing drawn. QtWayland 6.12 calls such a window not exposed:
Hyprland adds the xdg_toplevel `suspended` state to its configure when the workspace is hidden
(and drops it when shown), and a frame callback that doesn't arrive within 100 ms also counts.
Each change reaches the QWindow as a `QEvent::Expose` (QWindow has no signal for it), which
`OnScreen` watches through an event filter. `OnScreen.shown` is the item's `visible` and its
window's `isVisible() && isExposed()`; a window that shows without focus stays shown. Loops
(spinners, shimmer, the marquee, the lens wash, the shortcut demo, animated pictures) run on it.
One-shot motion that picks animate-or-jump keeps the plain `visible` check: a window isn't
exposed until its first configure, and a late frame callback would make it jump.
