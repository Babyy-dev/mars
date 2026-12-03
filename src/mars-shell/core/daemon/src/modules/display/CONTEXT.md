# display

`display` (INTERFACE 3.10): the screen's backlight, the keyboard's, and whether the night light
is on, as the OSD, launcher and hotkey service read them. All sysfs paths sit under
`MARS_SYSROOT` (default `/`).

## Writes

- `display.brightness {set}` (the OSD's drag, the launcher's
  "brightness 40"): `brightnessctl -q -d DEVICE set N`, N the share of max rounded half-even,
  never under the floor (1 % of max, at least 1: the screen never goes all the way off).
  The OSD's keys run their own step through `backlight.rs` too (osd/CONTEXT.md).
- `display.nightlight {on}` runs `mars-nightlight on|off` only when `on` isn't what the flag
  says; the flag's change is then seen through inotify.
- `display.brightness {step}` is the OSD key's step without its pop-up (`up`/`down` 5 %, `+N`,
  `-N`; nothing past the top or under the floor); the OSD uses the same step (`Step`).
- `display.kbd {level}`: `brightnessctl -q -d KEYBOARD_LIGHT set N`; fails on a machine without one.
- `display.dim {light: "screen"|"keyboard"}` and `display.undim {}` are hypridle's
  (`mars-idle-dim`). A dim keeps the level it found, once, and sets the screen to 2.5 % of its
  range (never under the floor) or the keyboard to 0; a light already that dim is left alone
  and not restored later. A second dim before the undim changes nothing, so the kept level
  is never an already dimmed one. The undim puts back every kept level, each on the device
  it was read from. The kept levels are also in `$XDG_RUNTIME_DIR/mars-idle-dim.json`, so a
  core restarted while dimmed (every deploy restarts it) still puts them back.
- `display.boost {on}`: on keeps the level it found (once)
  and eases to max; off eases back, but only if the brightness is still the last one it set
  (±1; someone pressed a key meanwhile otherwise). 8 steps 25 ms apart, ease-out
  `1 - (1 - i/8)^2`, rounded half-even.
  brightnessctl writes each step, as in the module's other writes. A ui that goes away while
  boosted (crash, restart) gets the same off.

## Sources

- Which lights (`lights.rs`, the one place that decides; power's battery saver asks it too,
  and every write names the device it found, never a pattern for brightnessctl to match: its
  own pick is the first in directory order, which can be a backlight that drives nothing):
  - The screen's backlight: the kernel's order of `type` first, firmware, then platform, then
    raw (Documentation/ABI/stable/sysfs-class-backlight; systemd and GNOME rank the same way,
    and a firmware one beside a raw one means the raw one may move nothing, as `nvidia_0` on
    laptops whose EC drives the panel).
  - Among equals, the one whose `device` is a connected built-in connector (`card*-eDP-*`,
    `-LVDS-`, `-DSI-` with `status` "connected") or the GPU that has one (`nvidia_0` hangs off
    the PCI device). Laptops with two GPUs register several raw ones (`amdgpu_bl0` beside
    `amdgpu_bl1`) and a DDC driver adds one per outside monitor; only this link says which
    moves the panel. Then the name.
  - A desktop whose only backlight is an outside monitor's DDC one gets that one: its idle
    dimming then dims the monitor. Returning none there would also take the brightness keys
    from a laptop whose panel connector has a name not listed above.
  - The keyboard's is the first LED whose name contains `kbd_backlight`: drivers call theirs
    `tpacpi::kbd_backlight`, `asus::kbd_backlight`, a second one `..._1`, per-zone ones
    `rgb:kbd_backlight`.
  - A machine with neither publishes no `backlight` and no `kbd`.
- `level` is value / max (the OSD's); `percent` is round(100 * value / max), None when max is
  0 (the launcher's Brightness).
- Night light: on while `$XDG_RUNTIME_DIR/mars-nightlight-on` exists, the flag the
  mars-nightlight daemon (src/mars-nightlight) keeps while the screen is warmer than neutral.

## How changes are followed (kernel facts)

- The kernel notifies `actual_brightness` with POLLPRI on every change, whether made through
  sysfs (logind, brightnessctl) or by a hotkey, so the backlight needs no polling.
- The keyboard LED's `brightness_hw_changed` gets POLLPRI only when the driver's own hotkey
  changes it; reading it fails (ENODATA) until the first such change, so read errors there are
  ignored. Changes made through brightnessctl (hypridle) aren't
  announced and show at the next re-read, which happens with every backlight change too.
- sysfs re-arms POLLPRI only after the attribute is read again from the start, hence the rewind
  and read after each wakeup.
- Regular files (a test's fake tree) can't be registered for POLLPRI; then the backlight's
  `brightness` file is watched with inotify instead.
- With no backlight at all, the tree is looked at again every 30 s.
