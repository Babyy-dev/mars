# osd

`osd` (INTERFACE 3.11) is the pop-ups: `osd.show` events on the `osd` channel, each one of
these dicts (`control` is "volume" or "brightness"):

- `{"kind": "message", "icon", "text", "off"?}`: with `off` it is a switch (mic, camera,
  touchpad, night light, Fn lock), and the ui slashes the icon; the icon is always the "on" one.
- `{"kind": "level", "icon", "value", "before", "muted", "push", "number", "control"?, "steps"?}`
- `nightlight on|off` (mars-toggle-nightlight, after the daemon switched) is the night light's
  switch, "Night light" with a `detail` line, the same `stated` as the `display` topic ("On
  until sunrise (06:18)"). The daemon writes its state file before it answers the switch, so the
  action reads that file once (`NightLightNow::read`, display's one formatter); when its `on`
  disagrees or there is no file it is "Night light on"/"off" with no detail.

## Commands

- The actions' logic (`actions.rs`), golden-tested against
  `goldens/osd.jsonl` (stand-ins for the mixer, the backlight and playerctl: the same calls in
  the same order, and the same pop-ups).
- The front door's `send osd ...` (mars-osd and the key bindings) and the commands `osd.volume
  {step}`, `osd.mic`, `osd.brightness {step}`, `osd.kbd {step}`, `osd.player {cmd}`, `osd.show {icon, text, off?}` (`send osd switch ICON on|off TEXT`),
  `osd.level {icon, n, max}`, all done one at a time in arrival order.
  The acting ones are never merged when sent without an id: each wheel step and key press counts.

## The world it acts on (world.rs)

`actions::act` runs on the blocking pool over `Desktop`, so its waits (50 ms, 300 ms) hold no
task, and each pop-up goes out as it is made ("Next" at once, the title after).

- Volume and mic: the level is the `audio` topic's (which already shows a write not yet echoed); changes are `audio.nudge`, `audio.toggle_mute` and `audio.set`
  (`mute: false` when raising unmutes). So the OSD's volume needs `--allow osd,audio`. The top
  is the output's `loudest` from `audio.effects`; above 1.0 the pop-up carries it as `top`, and
  the bar is drawn as a share of it.
- Brightness and the keyboard light: read from sysfs and set with brightnessctl (display's
  `backlight.rs`, which also picks the keyboard's LED), not through a display command:
  `--allow osd` is enough.
- Player: `media.control {cmd, debounce: false}` (a key press is never dropped; the bar wheel's
  bursts are), and what playerctl told (status, xesam:title) is read from `media.now` after the
  same waits. Needs `--allow osd,media`.

## Rules

- Wrong arguments are logged and give no pop-up. A backlight or keyboard light whose files
  don't read as numbers stops the action too, as does a max_brightness of 0, logged as a read
  failure, not as wrong arguments.
- Raising the volume unmutes.
- A step that moved the volume (not mute, not one pushing at either end)
  plays `audio-volume-change` through `sounds.play`, which drops a repeat within 150 ms.
- Brightness never goes all the way off: brightnessctl gets `--min-value` of 1 % of max (at
  least 1). A backlight whose files don't read as numbers gives no pop-up and is logged.
- After play-pause the player is asked for its status after 50 ms; after next/previous the
  title is read again after 300 ms, because the player takes a moment to report the new track.
  Which player playerctl asks is mars-media's choice (the media module's).
- `level` draws steps only up to 12; above that it is a plain bar.
- The keyboard light moves 5 % of its max per key, as the screen does, and at least one of
  its own levels (most have 2 or 3; some 100 or 255): `up`, `down`, nothing past either end.
  `cycle` (the one-key kind, and the Galaxy Book's hotkey service) steps up the same way, and
  from the brightest goes off. It always shows a `level` pop-up. A machine without one does
  nothing.
