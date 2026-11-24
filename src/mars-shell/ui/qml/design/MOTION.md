# qml/design: motion, memory, gestures

Part of the design system notes; the index is CONTEXT.md.

## Memory (PanelSlot)

Main.qml puts every panel in a `PanelSlot { name; [warm]; [keepsWindow]; Panel {} }`; the slot is
what `main.panels[name]` holds.

- Cold panels (sound, calendar, bluetooth, emoji, power): items are made on the first open
  (1-7 ms) and let go once the panel has been closed for `Tokens.releaseMs` (60 s). What only a
  panel's items knew (a page, a field's text) starts fresh, as the Python panels' on_show did. A cold open costs 3-15 ms more
  than a warm one and each release saves 1-9 MB. 60 s keeps a burst of use warm; longer saves
  nothing worth having, shorter only churns.
- Warm panels (`warm: true`: osd, notifications, launcher) are made `Tokens.warmAfterMs` (1.5 s)
  after start and kept for life: the first two must hear core's events, the launcher is typed
  into right after its key. Emoji stays cold: 15 ms slower open for 5-9 MB kept.
- Kept windows (`keepsWindow: true`: launcher, osd): the window (GL context, render thread, scene
  graph) stays while closed, the surface goes. Window creation is most of an open's time: ~5 ms to
  mapped instead of ~25, for ~9.5 MB. The notification center keeps its items but not its window.
  Keeping every cold panel's window too would open each ~20 ms sooner for ~4.7 MB each; not chosen.
- After items are let go the JS heap is collected and malloc_trim gives it back. Making the warm
  panels is followed by one trim too: without it the startup heap (~20 MB) waited for the first
  window to close.
  `MARS_UI_ALL_COLD=1` and `MARS_UI_RELEASE_MS` test the policy.

## Elastic and gestures

Resistance is d * (1 - 1 / (x * 0.55 / d + 1)). A fling into an end bounces, capped at 6% of the
height; a wheel just stops. On a critically damped spring a kick of speed v peaks at v / (w e),
so Nudge and Elastic kick with v = px * sqrt(k) * e.

A Nudge scales its content, and a pointer handler inside it would shrink with it: a press near the
edge then ends outside the shrunken bounds and `ReleaseWithinBounds` drops the click. So a Nudge's
own tap and hover handlers set `parent: <nudge>.hits`, an unscaled item its full width and
`hitHeight` tall (RoundControl: the disc, not the caption). Handlers of a part inside it (the
wallpaper tile's heart) stay where they are. Swipe flies off to 1.05 of its width.

Touchpad scrolling is Elastic's, not Flickable's (Qt's moves the list 1:1 and stops dead when the
fingers lift; Wayland sends no momentum). `Coast` (src/design) copies GTK 4.24's scrolled window:
content moves 2.5 px per finger pixel (MAGIC_SCROLL_FACTOR), the fling speed is the travel of the
last 150 ms over its span (the lift counts as a zero step), the list then slows as e^(-2t) (the
user chose the longer coast of 0.998 per ms over GTK's e^(-4t)) and stops under 0.1 px/s, and a
fling caught by the next scroll adds to the next one (GTK's velocity accumulation, 0.33 / 1.0 /
6). A coast running into an end kicks the rubber band with its speed. The pull past an end stays
1:1 with the fingers, as elastic.py's. The ends include the Flickable's `topMargin` and
`bottomMargin` (Glide's too). A mouse wheel (no scroll phase) is still Flickable's.
- Elastic takes every phased event, ScrollBegin too (it catches a coast and stops a wheel's
  flick): a Flickable that saw a ScrollBegin but never its ScrollEnd stays in its scrolling phase
  and treats later wheel notches as a held drag. A stroke whose ScrollEnd never reaches Elastic
  (it went to whatever was under the pointer then) ends after `letGoMs` of silence.
- Elastic calls the Flickable's `movementStarted`/`movementEnded` itself, so a panel's
  `onMovementStarted` hears touchpad scrolls (which never move the Flickable on their own).
- When a stroke ends, Qt rounds contentY to a whole pixel, so a coast stops only for an outside
  move of a pixel or more.
- Every later touchpad event is Elastic's, a zero one too: QtWayland rounds a slow stroke's delta
  to a pixelDelta of 0 but keeps its angleDelta, and Flickable reads that as a mouse wheel and
  starts a flick of its own, which moved the list under the fingers and cut the coast dead.
- Qt has no touchpad hold gesture: fingers resting on the pad don't stop a coast as in GTK. Qt's
  Wayland plugin reports every pointer event as the `touchpad` device (it registers no mouse), so
  `acceptedDevices: PointerDevice.Mouse` alone never matches.

A list that loads more sets `reach` (px) and listens to `startReached` / `endReached`: they fire
while the list, or the place its coast will come to rest, is within `reach` of that end, so the
page is asked when a fling starts. A move the list must make itself (rows went in above what is
in view) goes through `moveKeepingSpeed(move)`, which carries a running coast along; any other
outside move stops it.

## Wheels

A `WheelHandler` is `blocking` by default: it accepts the point before `onWheel` runs, so
`event.accepted = false` passes nothing on. With Qt's default vertical `orientation`, an idle one
refuses every event with no vertical delta, which is what a sideways touchpad stroke sends. So a
WheelHandler only goes where it takes every event it is offered, with both orientations when
sideways strokes count (Pager, the viewer's strip). Something that takes some events and passes
the rest (Swipe: sideways strokes, Elastic: anything with a scroll phase) is a `MouseArea` with no
buttons, whose `wheel.accepted = false` does pass the event on and which takes no presses or
hovers. Qt hands each wheel event to the items under the pointer from the top down, children
before their parents, with no grab for the stroke, so a row's Swipe decides before the list it is
in: Swipe's area sits under its content. Qt 6.12 hands an item the event before its own children
with a negative z (eventTargetsAppend), so Elastic's area lives inside the contentItem at z -1,
spanning the view: rows first, then Elastic, then the Flickable gets what it passes (a mouse
wheel). As a child of the Flickable itself it came after it, and the Flickable took the strokes
1:1 with no coast. Swipe passes a stroke until its first 6 px pick an axis, as swipe.py did, and
lets it go at the next ScrollBegin if its ScrollEnd went elsewhere (the list moved another card
under the pointer).

## Pages under the fingers (Pager) and a zoomed picture (Zoomable)

viewer.py's Pager and Stage. `Pager`: two fingers sideways on a touchpad or a drag (8 px claim)
move pages 1:1, stretched past an end; let go past a quarter of the way or flicked at 400 px/s
(speed over the last 100 ms, none if held still 60 ms) it goes over on `PAGE`, else back. Once the
incoming page is 0.55 in, `stepped(by)` fires mid-move and the offset shifts a page, so the name,
count and caption change with the picture, not after it lands; `turn(by)` slides up to two ahead.
A stroke is decided on its first moving event, as GTK's capture-phase controller did: sideways
(and `fingersTurn`) pages, anything else goes on as `scrolled` to the page, where `Zoomable` zooms
on a vertical stroke (1.25 per 20 px) or pans once zoomed (from the first event on, as Stage did).
The Pager owns the only wheel there, on an item above the pages; it takes every event (see
"Wheels"). A mouse wheel has no scroll phase: tilted sideways it turns, rolled it zooms at the
pointer. Zoom keeps the point under the pointer (or pinch centre) still; a zoomed picture never
shows past its edges (`fitted` is its size at zoom 1). Side pages are disabled.


## Fades and marks

- `Fade` is opacity on a `FADE` spring (~150 ms to 98 %, no overshoot), not a fixed ease: it
  sits beside spring cards (the picker's browser under its `FIT` card), keeps its speed when
  reversed, and starts at its `current` state. Dims of the same thing (DeviceHead's out of
  reach, WallpaperTile's arrival) use the same feel.
- `RoundCheck.springs` false sets the mark at once. The file browser binds it to `tapping`, so
  only a tap pops a check; a key-driven range is selection moving (DESIGN-RULES: keyboard moves
  instantly).
