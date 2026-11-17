# display

`display` (INTERFACE 3.10): the screen's backlight, the keyboard's, and whether the night light
is on, as today's OSD, launcher and hotkey service read them. All sysfs paths sit under
`MARS_SYSROOT` (default `/`).

## Writes

- `display.brightness {set}` is osd/actions.py's `set_level` (the OSD's drag, the launcher's
  "brightness 40"): `brightnessctl -q -d DEVICE set N`, N the share of max rounded half-even,
  never under the floor (1 % of max, at least 1: the screen never goes all the way off).
  The OSD's keys run their own step through `backlight.rs` too (osd/CONTEXT.md).
- `display.nightlight {on}` runs `mars-nightlight on|off` only when `on` isn't what the flag
  says; the flag's change is then seen through inotify.
- `display.brightness {step}` is the OSD key's step without its pop-up (`up`/`down` 5 %, `+N`,
  `-N`; nothing past the top or under the floor); the OSD uses the same step (`Step`).
- `display.kbd {level}`: `brightnessctl -q -d samsung-galaxybook::kbd_backlight set N`, as the
  power daemon sets it.
- `display.boost {on}` is shared/lightbox.py's Backlight: on keeps the level it found (once)
  and eases to max; off eases back, but only if the brightness is still the last one it set
  (±1; someone pressed a key meanwhile otherwise). 8 steps 25 ms apart, ease-out
  `1 - (1 - i/8)^2`, rounded half-even. The Python wrote through logind; here brightnessctl
  writes each step, as the module's other writes. A ui that goes away while boosted (crash,
  restart) gets the same off, which the Python couldn't do (its process was the ui).

## Sources in today's Python

- Backlight: the first of `/sys/class/backlight/*` by name (`sorted(BACKLIGHT.iterdir())[0]` in
  osd/actions.py `backlight()`). `level` is value / max (the OSD's); `percent` is
  round(100 * value / max), None when max is 0 (the launcher's Brightness).
- Keyboard: `/sys/class/leds/samsung-galaxybook::kbd_backlight` (power/system.py's `KBD_LED`).
- Night light: on while `$XDG_RUNTIME_DIR/mars-nightlight-on` exists, the flag the
  mars-nightlight daemon (src/mars-nightlight) keeps while the screen is warmer than neutral
  (launcher/settings.py's reading).

## How changes are followed (kernel facts)

- The kernel notifies `actual_brightness` with POLLPRI on every change, whether made through
  sysfs (logind, brightnessctl) or by a hotkey, so the backlight needs no polling.
- The keyboard LED's `brightness_hw_changed` gets POLLPRI only when the driver's own hotkey
  changes it; reading it fails (ENODATA) until the first such change, so read errors there are
  ignored. Changes made through brightnessctl (hypridle, the power daemon's saver) aren't
  announced and show at the next re-read, which happens with every backlight change too.
- sysfs re-arms POLLPRI only after the attribute is read again from the start, hence the rewind
  and read after each wakeup.
- Regular files (a test's fake tree) can't be registered for POLLPRI; then the backlight's
  `brightness` file is watched with inotify instead.
- With no backlight at all, the tree is looked at again every 30 s.
