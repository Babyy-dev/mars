# overview

The workspace overview (SUPER+Esc, four fingers up): src/mars-overview (Python, GTK) is the
spec; its numbers are in Tokens (`overview*`). Core gives the model (`hypr.overview`), the
fingers (`gesture.rise`) and the acts (`hypr.focus_window`, `hypr.focus_workspace`,
`hypr.move_window`, `spawn.cmd` for the four-finger-down screenshot); the pictures are
`LiveCapture` (src/overview).

## Motion kept from the Python

- The zoom is one value, 0 (zoomed into a card: the screen) to 1 (the grid). Every card is
  placed through the camera (`OverviewStage.placed`), not by scaling a parent: a scaled parent
  would draw the zoomed card from a grid-sized texture.
- Timed eases, not springs, on purpose: the user asked for the Python's motion. Opening 260 ms
  ease-out quart, closing 240 ms ease-in-out cubic; let go mid-swipe, the rest of the way at
  that pace (at least 120 ms, ease-out). Fingers are chased at 25/s (`Zoom.follow`), stretched
  past the grid by a quarter, up to 1.12. `Zoom` is in src/motion.
- The window shows once the screen capture arrived (or after 300 ms), and the zoom starts at
  its first frame, so the first frame is the screen exactly.
- The current card shows the screenshot until every window of it has a live frame; the bar's
  strip of the screenshot fades out as the zoom goes out (only the screen has a bar).
- A window dragged out of the current card drops the screenshot (`composed`), and so does
  re-reading the model after a move.

## Fingers

`OverviewSwipe` is app.py's swipe_begin/update/end: up opens following the fingers (30 mm is
the whole zoom), down while open and still closes the same way, down with it closed is a
screenshot past 10 mm. Let go: a flick past 100 mm/s goes its way; otherwise open past 0.35,
close under 0.65.

`gesture.rise` is a stream (latest wins), so a swipe's `begin` is lost when the core sends two
moves in one write (its touchpad thread drains a backlog when the machine is busy): the first
move seen of a swipe stands for its begin. An `end` with no move seen before it is the snapshot
a new subscription gets, never a swipe to act on.

## Not ported

- The respawn-after-close (the Python exec'd itself to give back GTK's memory): the panel is
  warm and the window goes with each close.
- Last time's JPEG thumbnails and grim (see src/overview/CONTEXT.md).
