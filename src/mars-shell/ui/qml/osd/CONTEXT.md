# qml/osd

- Core sends `osd.show` events (kinds: volume, brightness, mic, player, show, level, message). An
  "off" icon name is drawn as its "on" icon with a slash (`slashed`); the padlock is two icons
  drawn as one with a shackle that snaps.
- The pill's contents sit in its content box, inside the 1 px edge, so every x inside the
  pill counts from there (`levelAt`).
- A slash pulling back is stopped when it reaches nothing; its undershoot's rebound would draw a
  stub of it again. The padlock keeps its bounce.
- The kicks are speeds for critically damped springs: `popKick` 4.4 per second gives ~11% at
  the peak, `wobbleKick` 2.8 rad/s ~4 degrees each way.
- It can be touched: dragging past the bar's end stretches the pill after the pointer (a key's
  push stretches it with a kick); dragging a muted volume up unmutes.
- The window has no output: the compositor puts it on the focused one each time it appears.
