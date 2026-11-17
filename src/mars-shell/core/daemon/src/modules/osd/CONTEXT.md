# osd

`osd` (INTERFACE 3.11) is the pop-ups: `osd.show` events on the `osd` channel, each one of
osd/actions.py's dicts as it is (`control` keeps the Python's "volume" / "brightness"):

- `{"kind": "message", "icon", "text"}`
- `{"kind": "level", "icon", "value", "before", "muted", "push", "number", "control"?, "steps"?}`

## What is built

- The actions' logic (`actions.rs`), golden-tested against actions.py over the Python's
  stand-ins for the mixer, the backlight and playerctl (`goldens/make_osd.py`,
  `goldens/osd.jsonl`): the same calls in the same order, and the same pop-ups.
- The front door's `send osd ...` (mars-osd and the key bindings) and the commands `osd.volume
  {step}`, `osd.mic`, `osd.brightness {step}`, `osd.player {cmd}`, `osd.show {icon, text}`,
  `osd.level {icon, n, max}`, all done one at a time in arrival order (today's worker thread).
  The acting ones are never merged when sent without an id: each wheel step and key press counts.

## The world it acts on (world.rs)

`actions::act` runs on the blocking pool over `Desktop`, so its waits (50 ms, 300 ms) hold no
task, and each pop-up goes out as it is made ("Next" at once, the title after).

- Volume and mic: the level is the `audio` topic's (which already shows a write not yet echoed,
  as the Python's mixer did); changes are `audio.nudge`, `audio.toggle_mute` and `audio.set`
  (`mute: false` when raising unmutes). So the OSD's volume needs `--allow osd,audio`. The top
  is the output's `loudest` from `audio.effects`; above 1.0 the pop-up carries it as `top`, and
  the bar is drawn as a share of it.
- Brightness: read from sysfs and stepped with brightnessctl as the Python does (display's
  `backlight.rs`), not through a display command: `--allow osd` is enough.
- Player: `media.control {cmd, debounce: false}` (a key press is never dropped; the bar wheel's
  bursts are), and what playerctl told (status, xesam:title) is read from `media.now` after the
  same waits. Needs `--allow osd,media`.

## Python behaviour copied

- Wrong arguments (the Python's TypeError / ValueError / IndexError / KeyError, caught and
  logged) give no pop-up. A backlight whose files don't read as numbers stops the action the
  same way (OSError / ValueError), as does a max_brightness of 0 (ZeroDivisionError).
- Raising the volume unmutes.
- Not in the Python: a step that moved the volume (not mute, not one pushing at either end)
  plays `audio-volume-change` through `sounds.play`, which drops a repeat within 150 ms.
- Brightness never goes all the way off: brightnessctl gets `--min-value` of 1 % of max (at
  least 1). A backlight whose files don't read as numbers gives no pop-up and is logged.
- After play-pause the player is asked for its status after 50 ms; after next/previous the
  title is read again after 300 ms, because the player takes a moment to report the new track.
  Which player playerctl asks is mars-media's choice (the media module's).
- `level` draws steps only up to 12; above that it is a plain bar.
