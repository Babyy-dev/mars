# overview

The workspace overview (SUPER+Esc, four fingers up): src/mars-overview (Python, GTK) is the
spec; its numbers are in Tokens (`overview*`). Core gives the model (`hypr.overview`), the
fingers (`gesture.rise`) and the acts (`hypr.focus_window`, `hypr.focus_workspace`,
`hypr.move_window`, `spawn.cmd` for the three-finger-down screenshot); the pictures are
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

## Held while the fingers are down

A four-finger swipe goes up, so the screen must not sink under it. In a grid the slot of a
lower row is below the middle of the screen, and the straight way into it sinks. So while an
opening swipe is held, the camera is raised by `overviewHeldBack` of the way the slot's centre
lies below the screen's: the card nearly shrinks in place instead of sinking, and the whole
grid is raised with it, the upper rows partly off the top. A slot above the middle is not
held back (the top row moves as before), and each row further down is held a little lower
than the one above it. Let go, `hold` (PAGE) brings the grid down into place while the zoom
finishes.

- Tried and dropped: the card's centre raised to the same height for every lower row (6% of
  the screen above its middle). The user: it drags too far up; fine for the top row, but the
  ceiling should come down with the row.

- Tried first and dropped the same night: only the current card raised, the others on the
  straight camera. Held at the end of the swipe it sat on the card above its slot, then
  fell alone after the grid had settled; the user read it as a bounce.

- Only an opening swipe holds. A closing swipe, the key and a click take the straight way:
  nothing is in hand there, and a grid raised before the card grows would go up under
  fingers going down.
- Beaten: one row of cards, or the screen lifted over a strip of small cards (both rise from
  every workspace, both give up the grid's large cards; the user chose the grid, 2026-11-20).

## Fingers

`OverviewSwipe` is app.py's swipe_begin/update/end: four fingers up opens following the fingers
(30 mm is the whole zoom), four down while open and still closes the same way. Three fingers
down with it closed is a screenshot past 10 mm (app.py took it on four; moved so four down
does one thing). Three up is Hyprland's (SUPER: full screen). Let go: a flick past 100 mm/s goes its way; otherwise open past 0.35,
close under 0.65.

`gesture.rise` is a stream (latest wins), so a swipe's `begin` is lost when the core sends two
moves in one write (its touchpad thread drains a backlog when the machine is busy): the first
move seen of a swipe stands for its begin. An `end` with no move seen before it is the snapshot
a new subscription gets, never a swipe to act on.

## Not ported

- The respawn-after-close (the Python exec'd itself to give back GTK's memory): the panel is
  warm and the window goes with each close.
- Last time's JPEG thumbnails and grim (see src/overview/CONTEXT.md).
