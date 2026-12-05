# qml/settings/devices

The Devices pages of Settings (the rest of Settings: ../CONTEXT.md). Facts the code can't show:

## Keyboard & Mouse

- Every choice saves and applies at once (`input.set`), as Windows' do; the page shows the `input`
  topic, which is what Hyprland has, so a choice shows once Hyprland has run its Lua part again.
  Sliders send on settle, never per move: each call rewrites settings.toml and reruns the Lua.
- Layouts send the whole list each time (add, remove, make first); core works out the switch key
  and the options. The first layout is the one in use at login.
- "Add layout…" opens `AddLayoutDialog`, which asks `input.layouts` the first time it opens and
  keeps the catalog until Settings closes; the search filters it by name or exact code, Enter
  takes the first match. Layouts already in use are not offered.
- Caps Lock's row hides while Caps Lock switches layouts (core drops its other use then).
- Touchpad's rows show only while the topic's `has_touchpad`; Pointer speed is Hyprland's one
  speed for every pointer, the touchpad's too.
- Speeds read from the default the topic publishes (`sensitivity_default`, `scroll_speed_default`,
  input-feel.lua's): Pointer speed shows "Default" there and a signed percent either way; Scroll
  speed shows the factor over its default, so 100% is the default.
