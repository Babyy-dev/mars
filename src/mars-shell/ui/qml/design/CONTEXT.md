# qml/design: what the code can't show

The Python under `src/mars-legacy/mars_shell/shared/` (tokens.py, theme.py, rows.py, motion.py,
menu.py, marquee.py, elastic.py, swipe.py, detach.py, frost.py, lightbox.py, window.py) is the
spec. Numbers here were measured against today's GTK pixels unless the note says otherwise.

## Tokens

- `bodyClass` 14.3: GTK's theme draws a `.body` label at 1.1 x body, not the shell's CSS size
  (measured from today's Pango layout). Txt role `body` uses it, with fg at 0.75.
- `emojiScale` 1.25: Noto Color Emoji at a CSS size draws bigger in GTK than in Qt at the same
  pixel size (Pango fits the bitmap to the line). Every emoji size goes through it.
- `weight` is regular: GTK's "Adwaita Sans Medium" in settings.ini never reaches the shell's Geist.
- `placeholderAlpha` 0.25: GTK's theme dims an entry's placeholder once more on top of
  TERTIARY_ALPHA. A multiline field's placeholder is a plain label at TERTIARY_ALPHA.
- `selection` (#205291): nothing in the shell's CSS styles selected text, so GTK's default theme
  does (its blue, as drawn in an unfocused window). A token so it can become a Theme role.
- `ReadText`: selectable text (a message's words). It takes focus only once something is
  selected, so a click leaves typing where it was. Rich text is TextEdit's RichText (no
  StyledText there), links coloured by a `<style>`: RichText paints them in the app palette's.
  Its list takes `acceptedButtons: Qt.NoButton`: a mouse drag between rows doesn't scroll it.
  It styles `img { vertical-align: middle }`: core's inline custom emoji carry only a size, and
  QTextDocument sits an image on the baseline, which raised the line.
- `clawdColour` (#D97757) is Clawd's own colour, fixed, not a theme role.
- `fieldHeight` 32 is GTK's min-height 30 plus the 1 px border on each side. `heroIconGap` 12 is
  the hero image's own 6 px margin plus GTK's 6.
- `caretBlinkMs` 1200 and `caretBlinkTimeoutMs` 10000 are GTK's gtk-cursor-blink-time (on 2/3,
  off 1/3) and its blink timeout; the caret stays on after that.
- The switch knob was GTK's 100 ms ease-out; the user preferred a springy one (2026-11-17), so it
  slides on SNAP and stretches `switchSquish` px under the finger. `switchColorMs` 200 is the track.
- `releaseMs` and `warmAfterMs` come from "Memory (PanelSlot)". `beatMs` 600 is today's recording
  dot (`STATE_MS * 4` in bar/panel.py). `scrimBlur` and `pillBorderAlpha` are ported and unused.

## Reduced motion

`Tokens.reducedMotion` is the one switch, and only design components read it. Nothing sets it
yet: core's `theme` topic has no such field; bind the token to it when it gets one.
`Tokens.springy(feel)` gives an overshooting feel's damping-1 version while it is on. Presence
and Menu then only fade, Pages and SlideStack jump, Marquee stops and elides, the rest start at
full size or jump.

## Motion decisions

- Pages and SlideStack retarget: a second go/show while sliding starts the outgoing page (and an
  incoming page that was on screen) from where it is, so it never snaps back. The fixed ease
  restarts its time, as GTK's stack does.
- Pages move `pageShift` (60 px) and fade, not a full width as GTK's stack slid: the user chose a
  web prototype's push (2026-11-17). The leaving page keeps its own height while it fades, so a
  taller one is cut by the card, not by Pages.
- Arrive starts at 0.4 of its size, not 0.01 as motion.py does (DESIGN-RULES 2: never from
  nothing). Not yet seen with real messages (inbox is P3e).
- Presence draws its content as one cached texture while it moves, as the Python drew a picture:
  re-rasterising text at every scale costs frames and memory. The texture spans `shadowRoom`
  around the card, because a layer only holds its item's rect: a Glass shadow outside it was cut
  off while moving and appeared once the card settled. It snaps into place once within half a
  pixel and slow, as the springs' tail would keep it up ~300 ms longer. The compositor's blur
  stays on while it enters and while leaving until half faded (motion.py's stand-ins); BlurArea
  reads `blurGate`.
- The Marquee is the one motion not on the frame clock: constant speed reads as text moving past
  (a spring wouldn't). It steps whole device pixels on a timer (~45 a second at scale 1.6), timed
  from the clock so a late timer doesn't slow it, and only while running and on screen.

## Menu (menu.py)

While it fades after a choice it still has the keyboard, as a GTK popover keeps its grab: a key
then ends it at once and goes on to what the choice focused (Reply, then typing at once), except
Enter, Escape and Space, so Enter held down after a choice doesn't send. Its rows go by index: a
model would turn the choices into variants and drop their calls. A press outside only closes it
(a GTK grab ate that click). A "checked"/"unchecked" row flips in place and the menu stays.
TextZoom.factor lives on the QQuickWindow, so it ends when an AppWindow closes; Txt and ReadText
zoom their `size` (a Txt never sets `font.pixelSize`). A submenu's list may be a function, made
when it opens (a checklist from a topic that may still be on its way). Taller than the room on
its side, the choices scroll (a ScrollBox); it opens on the side with more room.
`overChoices` / `underChoices` are components over / under the choices (a message's reactions;
the status popover); `over()` opens above a thing, as menu.py's head and over().
Only an inner item moves to the window's content, never the Menu itself: a Row or Column marks a
hidden child `culled` (not drawn, no pointer events) and clears that only while it is still its
child, so a Menu that left one while hidden took the keyboard and never showed. `WindowDialog`
still moves itself: don't declare one inside a positioner (ScrollBox's and PanelCard's children are).

## Controls copied from GTK

- `Tint` is a rectangle filled with the foreground at `level`, following on `stateMs`: every hover,
  selected and resting fill. Text colour fades and opacity crossfades stay their own `Behavior`s.
- Button: primary is accent with bg ink at 600, hover shade 1.08, 14 px in; plain is bare until
  hovered, 4/8 px in; icon is 24 px square with SMALL corners. Disabled controls fade as one picture.
- Buttons and Tiles take Tab focus and show `FocusRing` (fg at `focusRingAlpha`, 2 px). GTK
  showed its own focus ring on keyboard focus; the accent stays for "on".
- Keyboard selection is drawn at once; only the hover fill tints in.
- Tile (theme.py `.tile`): fg at HOVER, twice on hover, solid fg when chosen with bg ink.
- Field: a search field keeps the clear icon's room while it is hidden, as Gtk.SearchEntry does.
  Its text sits 1 px lower (`translateY(0.5px)` on both sides in the CSS). The hero's images keep
  6 px to their right.
- Slider: laid out as GTK lays out a Gtk.Scale (6 px above, 2 at the sides, trough 9 px down). A
  press on the trough warps the knob there. Not focusable: the keys belong to the OSD.
- Switch: `toggled` fires only when the user flips it, as Gtk.Switch's state-set.
- MultilineField: no scrollbar (GTK's EXTERNAL policy). Caret draws GTK's blink; the input's own is hidden.
- SettingsRow: the half-pixel offset is rows.py's even-row fix. Its hover fill rounds itself at a
  Group's ends because GTK clips to the group's corners. An inline-edited title keeps at most half
  the row. Disabled, only its words and value fade to half: its controls fade themselves, so none
  fades twice. Settings pages put rows in a `SettingsGroup` (a roomy Group): at least `roomyRow`
  tall, `roomyRowRoom` above and below the words; rows in a detail inherit it. Panels stay dense.
- ConfirmDialog is the in-window question before an action that disrupts something outside the
  window (Settings closing Steam). It moves itself to the window's content item on `ask()` so it
  dims the whole window; a quick yes/no about something in a panel stays a Menu under the control.
- Tip copies GTK 4.24's gtktooltip.c: 500 ms, or 60 ms while browsing within 500 ms of the last
  tip. The anchor is the widget grown by 4 px (MAX(4, cursor size 24 - 32)); over 56 px tall it is
  the cursor's square at the pointer less 4 instead; the tip hangs centred under it, pushed
  sideways to stay within 32 px of the pointer, flipped above or slid sideways when it doesn't
  fit. A tip shown without a pointer position takes the widget's middle. Its words wrap at 50
  average characters (GTK's max-width-chars 50) and stop at 8 lines with an ellipsis (GTK has no
  limit; 8 fits the bar's Claude list, the longest tip written on purpose, and keeps a pasted
  prompt from filling the screen).
- Tip is an xdg_popup of the owner's window (`TipWindow`, Qt's `_q_waylandPopup*` window
  properties), so the compositor places it: a client can't know where its layer surface or app
  window sits on screen, so a tip on screen coordinates landed elsewhere for anything not at the
  output's top-left.
- BarModule and the calendar's months step through `WheelSteps`: whole notches of 120 step, and a
  touchpad's travel adds up to notches (QtWayland gives it 12 angle units per pixel, so a step per
  10 px, as GTK's DISCRETE scroll controller). Wheel up is -1, as GTK's dy < 0. A changed glyph
  pops from 0.72, the first one doesn't. WheelSteps sits under a cursor-setting MouseArea, never
  inside it: Qt 6.12 shows the arrow of a MouseArea nested in the hovered one, even a disabled
  one, so the bar never showed the hand.

## Cards fit their content

Popover and Sheet cards (the Presence's `fitsCard`) take a new size on `FIT` instead of jumping:
the Glass's box and its content are laid out at the new size at once, and only what is drawn
(shadow, blur region, face, `backdrop`) follows the springs, held at `holdAt` (a hung panel's top,
a floating one's bottom, a sheet's middle; a hung panel whose width changes is hung again and
held at the point that stayed). While it moves the content is clipped to the drawn card less its
padding, which stays inside the rounded corners; at rest nothing is clipped (focus rings and
swiped cards may leave the content box). The layer surfaces don't change: Popover and Sheet
already cover the output and take every click. A floating Detach card's input region is its
laid-out box, so for the ~0.3 s of a resize it differs from the drawn card.
- Room-openers (Grow, Reveal, Swipe's fold, Arrive) already move what is under them; while one
  moves, the cards around it follow it exactly (`CardFollows`): a spring chasing a moving target
  lags ~40% and loses its overshoot (simulated). They keep their own feels. Grow animates its
  implicitHeight on purpose, so the card around it grows with it.
- Opening jumps the size (Presence.enter from hidden, and every change while not on screen).
- Rejected: a rounded clip (layer + round.frag) while resizing (text softens in the layer, sharpens
  at the end; the padded content box never reaches the corners anyway); resizing the window per frame.

## Surfaces

- Glass is every floating surface; its shadow needs SHADOW_ROOM around it in its window.
- GlassFace is the material, one shader pass instead of stacked items. The fg hairline is drawn
  over the tint in the same pass, so the backdrop never shows under a translucent border. Menus and
  tips use it opaque (`ground: 1`): they sit inside other windows, where nothing blurs behind them.
- Popover `inUse` is open or still leaving. What fills the card (a panel's topics, a clock it
  follows) keys on it, not `isOpen`: `isOpen` turns false as the leave starts, and a topic
  dropped then empties its rows, so the card collapsed in place instead of leaving whole. The
  Python let go of them only in on_hide. `ui.shown` still follows `isOpen`.
- Popover `contentReady`: a panel names the topics that size its card (`sinks.ready && ...`), and
  open waits for them, or for `appearWaitMs` at most, before the first frame. A cold panel used to
  open short and grow on its second to fourth frame as its lists landed (Wi-Fi 70 to 503 px,
  Bluetooth 70 to 461, power 128 to 493, Now Playing 199 to 226). The wait is one core round trip (~20-30 ms measured). Keeping those topics subscribed while
  closed was the other way: it costs core work for every panel nobody opens and still misses a
  panel released cold. `ui.shown` is set at open, not at the first frame, so core starts what it
  does only while a panel shows (Now Playing's lyrics) during that wait.
- Size an item from its own condition, never from `visible` (`height: hasNext ? h : 0`, not
  `visible ? h : 0`). `visible` is false while any ancestor is hidden, and Presence hides its
  content until the first frame of its fade, so such an item lays out at 0 for the first frame
  and then pops in (the media player tabs did).
- Popover `placing`: a panel that must ask where it opens (the emoji picker) calls `placed()` in
  `opening`; the window is shown then, or after `appearWaitMs`.
- Popover: a left press on another bar icon closes this panel and opens that one; on its own icon
  it only closes. With the bar hidden the card hangs at its side's corner. Under the right half of
  the bar it is held by its right edge. `seenUntilGone`: the panel stays in `ui.shown` until its
  leave ends, for data core drops when the panel goes (the clipboard's history, clipboard.py's
  on_hide).
- Sheet and Frost: the frost is its own layer, drawn once; the sheet comes after its first frame
  or a fallback timer. Hyprland fades both layers on the way out (animate_leave False). Sheet
  closes on a press outside its card and hands keys out as `keyPressed`, as Popover.
  `Tokens.layerFadeMs` is Hyprland's fade of a layer (windows.lua `layersOut`): what must not be
  drawn under a fading sheet waits that long.
- Lightbox: the fixed point mapping the hero's rect b onto the source's rect s is
  o = (s - r b) / (1 - r), r = s.width / b.width, so Presence can grow it out of a point.
  `bright` asks core's display.boost; core restores the backlight unless it changed meanwhile.
- Detach: off the bar its bottom edge stays where it was left, so what opens inside grows it
  upward, never past the bar; only the card takes the pointer, the keyboard on demand, on the top
  layer.
- AppWindow: Hyprland draws its corners, border, shadow and blur, and sizes it by title through
  window rules. Its ground is GlassFace at `glassAlpha` with no hairline (Hyprland's border is
  the edge). Inner parts of an app window paint no full-bleed ground of their own, or the glass
  is lost. Closing it only hides it. `open` on one already open brings it forward, and Hyprland's
  `focus_on_activate` takes the user to it across workspaces (seen 2026-11-19); SUPER+C is
  `open messages` for that, never `toggle`.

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
- After items are let go the JS heap is collected and malloc_trim gives it back.
  `MARS_UI_ALL_COLD=1` and `MARS_UI_RELEASE_MS` test the policy.

## Elastic and gestures

Resistance is d * (1 - 1 / (x * 0.55 / d + 1)). A fling into an end bounces, capped at 6% of the
height; a wheel just stops. On a critically damped spring a kick of speed v peaks at v / (w e),
so Nudge and Elastic kick with v = px * sqrt(k) * e. Swipe flies off to 1.05 of its width.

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

## Now Playing parts (media, P3d)

Ported from panels/media (seek.py, wave.py, widgets.py, art.py); the numbers sit in each file.
- `MusicWave`: five bands eased on `Feels.voice` (wave.py's own rise 18/s and fall 6/s would be
  a feel of their own, which needs `shared/spring.py`), lifted by a power of 0.65, drawn by
  `hills.frag` on the played part only; the frame ticker runs only while a band is up.
- `LyricLine` / `SungWord`: while a line is being sung each word is its own layer (only then)
  whose shader wipes the light across it; the line's `lit` spring jumps to 1 when it starts and
  glides to 0 after, so the words come back down. Words keep the spaces they had: NetEase splits
  some words without one.
- `CoverWash` / `CoverBackdrop`: the cover washed once into two small textures that four copies
  turn and drift over the card; the clock runs at `rate`, which eases to 0 on `DRIFT` when the
  music stops, and then nothing ticks. The copies are drawn together at a quarter size and blurred
  there (`BlurredCopy`, sigma 15: widgets.py's live blur, GSK radius 30). Without that blur their
  own shapes show as blotches. The Python ran these at 20 fps on one shared timer; here they are
  on the frame clock.
- `BlurredCopy` (the one blur; `ScreenBlur` is one under a dim): the item rendered into a texture
  `shrink` its size, two Gaussian passes of `sigma` item px there, stretched back. No averaging
  before the shrink: at sigma 5 it changed a screen of text by at most 8 of 255 (measured).

## A conversation's parts (inbox thread, P3e)

Ported from look.py's CSS for `.bubble`, `.card`, `.poll`, `.corner`, `.pinned-bar`, `.attached`,
`.unread-line`, `.notice-line` and the viewer (chat/viewer.py); the numbers sit in each file.
`MessageBubble` takes `roomy` for a mail's full-width card, with `hovered` tinting a folded one.
`MediaShot` is a picture's place (`PicturePlace` sizes it, `AlbumGrid` lays out an album).
- `MediaStage` (viewer.py's) sits over a copy of what it covers (`behind`) blurred at an eighth
  of its size and darkened (SHRINK 8, DIM 0.72), which hides the original (the window is
  see-through: it would show sharp). The picture is inset by `gutter`, so the arrows sit beside it;
  a click anywhere but the picture, caption, a button or a strip cell closes it, not after a drag.
- A map card's top corners stay square: Qt has no clip to a rounded rectangle for a group of
  tiles short of a shader pass.
- `ChipField` holds chips and a line to type more (comma, Enter or Tab makes one, Backspace takes
  the last back to text, leaving the field makes one of what was typed), with the owner's
  `suggestions` under it; the line sits after the last chip while 80 px are left on that row,
  placed once the Flow has laid out (a Flow can't size its last item to the rest of the row).
  `Chip.error` draws a wrong one.
- A reaction pill shows its `picture` (custom emoji).
- `Avatar.mark` draws `AvailabilityMark` on the face's edge at 45° (`markAtTop` when an app badge
  holds the bottom corner): a green dot, a dim-ink ring, a moon (paused) or headphones (huddle), in
  a ring of `Theme.bg`. Others' marks change in place (many on screen, not acted on); only
  `markPops` (your own, after your Active / Away) pops from 0.4 on `POP`, ~1.7 px past a 15 px mark.
- `StatusEmoji`: a `:name:` without its picture yet shows nothing.
- `EmojiButton` asks the emoji panel through the singleton `EmojiAsk`: the pick comes back to the
  caller instead of being typed (`emoji.type` types into whatever has the keyboard once the
  picker has gone, and a ZWJ sequence typed key by key arrives in pieces). The pick takes the
  ask at once; every close drops what is left, so a picker reopened mid-leave by a key never
  answers an old ask.

## Pick lists and the session sheet (clipboard, session)

- `PickRow.glyphLead`: the clipboard's narrower glyph column (21 + 11 px, rows 41 px like today's);
  the launcher's are 28 + 12. `ChoiceTile`: the pointer chooses, as GTK grabbed focus on enter.
- `RoundImage.natural`: shown at the picture's own size (a thumbnail core already fitted), as
  GtkPicture with `can_shrink` off; nothing until it has loaded.

## Over a frozen screen (the lens)

From mars-lens's canvas.py and panel.py (numbers in each file): `Spotlight` with no aura and an
opaque shade rounds a card's corners from outside; `TextOverPicture` is QtRendering since it is
drawn scaled; `Field` kind `bare` is a hero's text with no ground or icons, inside a pill that
draws its own.

## The workspace overview's pieces (mars-overview's view.py)

`WorkspaceCard`: wallpaper cover-fit as swaybg -m fill, the screenshot over the current card until
its windows are live. `ScreenBlur` is a `BlurredCopy` at a quarter size, sigma 5 there (GSK's blur
radius 10 is sigma 5), redrawn only when its source changes, which the screen picture never does.
`RingEdge` is uniforms only, so a corner radius that changes every frame of the zoom rebuilds
nothing. `FramePulse` is the capture clock's pixel (src/overview/CONTEXT.md). Labels and pills are
drawn at grid size and scaled with the camera (`QtRendering`).

## A call's stage (inbox call card)

A call is drawn on a stage that stays dark in either theme, as video players are. `VideoFeed` is
the C++ item in `src/video`. `PhotoBackdrop` loads their photo at a few pixels and stretches it:
a soft wash with no blur pass, then dimmed. `RoundControl`: `on` is the light fill of a toggle
you set (muted, camera off), `kind` "stop"/"go" the solid red and green; disc-wide, so a changing
caption never moves the row.
- A DarkStage takes every press on it, except on a Movable card (`takesPresses: false`, as the
  call's stage and a SelfView's ground have it), where a press on no control is the mover's.
- Movable: a card on a full-screen keyboard-less layer that the pointer moves and, with
  `resizable`, resizes by its corners at `aspect`. Its place is a pinned point (`anchorAt`) and
  the corner of the card held there (`pin`), so a card that grows or shrinks (a collapse, a
  resize, a tray opening) stays at its corner; after a move it is pinned at the corner nearest
  the screen's. Detach is the other way a card gets loose: a panel taken off the bar.

## The lock screen (LockFace, GlassClock, LockField, Lift)

- One scene for lock surfaces and the veils around them (`qml/lock/CONTEXT.md`). `cover` (0
  desktop, 1 locked; `COVER`) drives all of it, so a finger holds it anywhere: backdrop opaque
  from 0.6, 4% zoom, the clock flying home from a Txt copy of the bar's time (`barTime`, out by
  5%, then the glass in: never two fonts at once). Date, Claude line, field, music are `Extra`s
  arriving on ENTER past their `from` going up, all leaving when the target drops.
- GlassClock: a Nunito Black digit stencil (digits-only cut in `ui/fonts`, OFL), the backdrop's
  blurred texture through it with lens, white, sheen, rims (stencil minus a shifted copy) and a
  shadow; a minute melts (`MELT`). `Lift`: a blurred black copy under white words. Field: shown
  once typed in, refusals `WOBBLE`, dots a ListModel (a count Repeater rebuilds all per key).

## Settings parts

The Settings-only parts (`FlowTile`, `ScreenPreview`, `Desk*`, shortcut demos, the arrangement's
`ScreenStage`/`ScreenTile`): qml/settings/CONTEXT.md. `DeviceOutline` draws a device's screen
from core's `shape` at any size (its owner springs it), knowing nothing of the stage.
`DevicePortrait` fits one into a filled tile by the device's aspect (a phone's when unknown)
with a status mark (spinner, check, red cross or exclamation, popping on POP).
- `BlurFade`: one of several stacked faces swapping in place. The leaving face's sharp copy
  fades faster than a blurred copy of it (`BlurredCopy`, made visible only while moving), so it
  dissolves; the arriving one comes the same way back from 0.97 on ENTER. FADE drives both.
- `Morph`: an item travelling between two places and sizes by its owner's spring (`at`). While
  moving it is laid out at the larger size and drawn scaled from a layer; at rest at its own size.
- `SlideRow` of `SlideItem`s: a row whose items slide into a gap while the one leaving fades
  (`present`) and resize to `wide` on FIT, drawn scaled while moving. Its implicit size is
  where it lands; `drawnWidth` is where it is.
- `SettingsRow.detail` opens under the row in a `Grow`; it is made on open and destroyed
  `detailKeepMs` after closing, then `gc()`, so a closed row holds nothing. Rows inside a detail
  are `nested` (a lead one step in, at `textIndent`); under a Group's last row the last one
  rounds to its corners.
- `PlayButton`: core answers a preview once playing (after any download): `busy` until then;
  nothing tells when it ends.
- `Slider` is controlled: while held it draws the dragged value and emits `moved`; the owner's
  `value` binding stays in charge and wins on release (`released`). A wheel over a slider inside
  an interactive Flickable scrolls the list instead. `SliderRow` never rounds, the owner snaps.
- Dragging into order (`Reorder`, worn through `Reordered`; rows take it by `ReorderGrip` or a
  `ReorderHandle` (⠿) at their end; a `PillRow` by `reorderable`; a Menu's choices styled
  `"movable"`, whose order comes back through `moved` and `rearranged(list)`): the owner's model
  changes a moment after the drop, mid-glide, so `commit()` hands each item's distance still to go
  to the item now in its place and nothing jumps; no answer in 1.5 s and everything glides back.
  A PillRow keeps showing `laid` until then (its Repeater rebuilds on every new `choices`), takes
  the press with a MouseArea (the Flickable drags along the same axis and would steal a handler's),
  and never writes `chosen` (that dropped the owner's binding: the first pill stayed lit). The
  dropped row lands on `ARRIVE`; rows of different heights pass `spans`.
- `NameLine.org`: a Slack Connect company after the name, in tertiary ink, at most half the room.
- `WindowDialog` (ConfirmDialog is one) sits under menus (z), so a row's
  Menu opens over it, gives the keyboard back to what had it when it closes, and closes on a press
  outside after the press.
