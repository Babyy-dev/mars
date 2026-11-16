# qml/osd

`src/mars-legacy/mars_shell/panels/osd/` (pill.py) is the spec.

- Core sends `osd.show` events (kinds: volume, brightness, mic, player, show, level, message). An
  "off" icon name is drawn as its "on" icon with a slash (`slashed`); the padlock is two icons
  drawn as one with a shackle that snaps.
- GTK paints the pill's contents in its content box, inside the 1 px edge, so every x inside the
  pill counts from there as pill.py's do (`levelAt`).
- A slash pulling back is stopped when it reaches nothing; its undershoot's rebound would draw a
  stub of it again. The padlock keeps its bounce.
- The kicks are speeds for critically damped springs: `popKick` 4.4 per second gives ~11% at
  the peak, `wobbleKick` 2.8 rad/s ~4 degrees each way.
- It can be touched: dragging past the bar's end stretches the pill after the pointer (a key's
  push stretches it with a kick); dragging a muted volume up unmutes, as on a phone.
- The window has no output: the compositor puts it on the focused one each time it appears.
