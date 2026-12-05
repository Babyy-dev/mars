# qml/osd

- Core sends `osd.show` events (kinds: level, message). A message with `off` is a switch: its
  icon gets a slash drawn in or pulled back, with a pop (on) or a wobble (off). The icon itself
  is never told apart by name; any theme icon can be a switch. `padlock` is drawn here, and its
  `off` opens the shackle instead of slashing.
- The pill's contents sit in its content box, inside the 1 px edge, so every x inside the
  pill counts from there (`levelAt`).
- A slash pulling back is stopped when it reaches nothing; its undershoot's rebound would draw a
  stub of it again. The padlock keeps its bounce.
- The kicks are speeds for critically damped springs: `popKick` 4.4 per second gives ~11% at
  the peak, `wobbleKick` 2.8 rad/s ~4 degrees each way.
- It can be touched: dragging past the bar's end stretches the pill after the pointer (a key's
  push stretches it with a kick); dragging a muted volume up unmutes.
- The window has no output: the compositor puts it on the focused one each time it appears.
- A message may carry `detail`, a second, quieter line under its text (the night light's
  "Until sunrise"); the two lines sit centred in the pill together.
