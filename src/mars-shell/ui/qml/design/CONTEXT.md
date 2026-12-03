# qml/design: what the code can't show

Numbers here were measured from the original GTK shell unless the note says otherwise.
Other notes: MOTION.md (PanelSlot memory, elastic, gestures, wheels, Pager, Zoomable, Expand, Parallax), PARTS.md
(Now Playing, conversation, pick lists, lens, overview, call stage, lock screen, Settings parts,
Store, Keypad keys).

## Folders

One QML module (`Mars`): a type is found by its name from any folder, so where a file sits
never changes how it is used. New parts go in the folder whose first line fits them.
- `base/`: the singletons (`Tokens`, `Format`, `Tip`, `ListKeys`, `EmojiAsk`), text, tints,
  focus, hairlines and gaps. `Format` is the one place for shared words (`count`, `failure`
  of a call, file `jobVerb`, `nameIn`, sizes, times); shown counts use `count` or `number` (10,000).
- `glyphs/`: glyphs, icons, keycaps and marks.
- `controls/`: buttons, switches, sliders, checks, choice tiles, pill rows, tabs.
- `fields/`: anything typed into.
- `surfaces/`: glass, shadows, popovers, panel cards, sheets, dialogs, windows, menus.
- `pages/`: a page's frame: pages, headers, footers, groups of settings, empty states.
- `rows/`: one line of a list or a form, and sortable columns.
- `scroll/`: scrolling, elastic edges, wheels, paging, zoom, what is near view.
- `drag/`: swipes (`WorkspaceSwipe`: an output's three-finger workspace swipe), reordering, drops (`DropZone`; `bare` keeps only its drop and light), moving and detaching cards.
- `motion/`: things arriving, leaving, growing and moving.
- `status/`: spinners, progress, gauges, badges, counts, state dots, curves.
- `pictures/`: avatars, rounded and recoloured pictures, wallpapers, QR codes.
- `calls/`: no pixels; what a control or page asked core, what is out and what came back
  (`HeldPick`, `NewestCall`, `InFlight`, `CoreReplies`): `calls/CONTEXT.md`.
- `parts/<surface>/`: the parts only one big surface draws (media, chat, call, voice, lock,
  lens, overview, devices, settings, demo); PARTS.md has their notes. A part a second surface
  starts using moves up to the shared folder it fits.

## Tokens

- `bodyClass` 14.3 is 1.1 x body. Txt role `body` uses it, with fg at 0.75.
- `emojiScale` 1.25: Noto Color Emoji draws smaller in Qt than in the original at the same
  pixel size. Every emoji size goes through it.
- `weight` is regular, in the shell's Geist.
- `placeholderAlpha` 0.25: an entry's placeholder is dimmer than TERTIARY_ALPHA. A
  multiline field's placeholder is a plain label at TERTIARY_ALPHA.
- `selection` (#205291): the selected-text colour, a token so it can become a Theme role.
- `ReadText`: selectable text (a message's words). It takes focus only once something is
  selected, so a click leaves typing where it was. Rich text is TextEdit's RichText (no
  StyledText there), links coloured by a `<style>`: RichText paints them in the app palette's.
  Its list takes `acceptedButtons: Qt.NoButton`: a mouse drag between rows doesn't scroll it.
  It styles `img { vertical-align: middle }`: core's inline custom emoji carry only a size, and
  QTextDocument sits an image on the baseline, which raised the line.
- `clawdColour` (#D97757) is Clawd's own colour, fixed, not a theme role.
- `fieldHeight` 32 is a min-height 30 plus the 1 px border on each side. `heroIconGap` 12 is
  the hero image's own 6 px margin plus 6.
- `caretBlinkMs` 1200 and `caretBlinkTimeoutMs` 10000: the caret is on 2/3 of a blink and off
  1/3, and stays on after the timeout.
- The switch knob slides on SNAP and stretches `switchSquish` px under the finger.
  `switchColorMs` 200 is the track.
- `releaseMs` and `warmAfterMs` come from "Memory (PanelSlot)". `beatMs` 600 is the recording dot.

## Corners

Every rounded box is a `RoundedBox` (the card shaders' superellipse); `Rectangle` is only a square
fill. The knobs are `Tokens.window`, `card`, `control`, `small`, set live by core's `corners`.
- Containers declare `Concentric.radius` on the item whose bounds are the drawn card: Glass's
  `cardFace` (its content lives inside it, so nested items find it), `GlassFace`, the Menu card
  (`control`), `RoundedLayer`, and an AppWindow's content item (`window`, through a `Binding`:
  AppSurface is not an Item). `Group`, `InsetCard` and `RoundedLayer` nest as well
  (`Concentric.minimum: Tokens.control`, `Concentric.radius: Concentric.largest`).
- Nested items take `Concentric.minimum` (`control` for cards, tiles, pictures and list-row tints
  such as `ChoiceTint`; `small` for menu rows) and read `Concentric.largest` where one radius is
  needed (a FocusRing, a Shadow, `SettingsRow.groupCorner` through `Group.radius`).
- Controls (`control`, `small`, capsules) stay plain knobs; a SettingsRow's fill rounds only its
  group's outer corners, so the rows between stay square.

## Reduced motion

`Tokens.reducedMotion` is the one switch, and only design components read it. Nothing sets it
today: core's `theme` topic has no such field.
`Tokens.springy(feel)` gives an overshooting feel's damping-1 version while it is on. Presence
and Menu then only fade, Pages and SlideStack jump, Marquee stops and elides, the rest start at
full size or jump.

## Motion decisions

- Pages and SlideStack retarget: a second go/show while sliding starts the outgoing page (and an
  incoming one on screen) from where it is, never snapping back; the ease restarts.
- Pages move `pageShift` (60 px) and fade instead of a full width. The leaving page keeps its
  own height while it fades, so a taller one is cut by the card, not by Pages.
- Arrive starts at 0.4 of its size, not 0.01 (DESIGN-RULES 2: never from nothing).
- Presence draws its content as one cached texture while it moves: re-rasterising text at every
  scale costs frames and memory. The texture spans `shadowRoom` around the card, because a layer
  only holds its item's rect: a Glass shadow outside it was cut off while moving. It snaps into
  place once within half a pixel and slow, as the springs' tail would keep it up ~300 ms longer.
  The compositor's blur stays on while entering and leaving until half faded (BlurArea reads
  `blurGate`).
- The Marquee is the one motion not on the frame clock: constant speed reads as text moving past
  (a spring wouldn't). It steps whole device pixels on a timer (~45 a second at scale 1.6),
  timed from the clock, and only while running and on screen.

## Menu

While it fades after a choice, or after `leave()` from its `overChoices` (a field's Enter), it
still has the keyboard: the card is disabled while leaving, which drops Qt's focus, so the keys
move to a catcher outside it, and closing gives them back. A key
then ends it at once and goes on to what the choice focused (Reply, then typing at once), except
Enter, Escape and Space, so Enter held down after a choice doesn't send. Its rows go by index: a
model would turn the choices into variants and drop their calls. A press outside only closes it
(a grab would eat that click). A "checked"/"unchecked" row flips in place and the menu stays.
TextZoom.factor lives on the QQuickWindow, so it ends when an AppWindow closes; Txt and ReadText
zoom their `size` (a Txt never sets `font.pixelSize`). A submenu's list may be a function, made
when it opens (a checklist from a topic that may still be on its way). `keyed(label, keys)` is
the one way to write a choice with a shortcut hint (`["", label, "", "", keys]`). Taller than the
room on its side, the choices scroll (a ScrollBox); it opens on the side with more room.
`overChoices` / `underChoices` are components over / under the choices (a message's reactions;
the status popover); `over()` opens above a thing. The part over the choices holds the card's
focus, so a field in it with `focus: true` takes the keyboard when the menu opens.
`confirmWithAnswer(item, verb, heading, answered)` is the one way to ask before a destructive
action: a single red choice under `item`; `answered(true)` on the choice, `answered(false)` once the
menu closes, another menu replaces it or it can't open (no window), so a held switch never waits
on a question nobody sees. `popupWithAnswer` takes the answer in, after the one it replaces is
settled. `confirm(item, verb, heading, fn)` is that with `fn` run
on yes. A row with a `held` property stays highlighted while it is open.

## Status tones

One vocabulary for status colour: `"on"` (accent), `"attention"` (orange), `"danger"` (red), else
quiet. `Tokens.tone(name, quiet)` is the only mapping; StateDot `tone`, SettingsRow `subTone`
(`subError` is `"danger"`), Badge `tone`, and `Txt` role `"danger"` all use it. A SettingsRow
`destructive` row has a red title.

## Shake

`Shake` is the wrong-password wobble (`play()`, `offset`): the Polkit card and the lock field both
translate by its `offset`, kicked at `Tokens.shakeKick`.

## Menus and dialogs in a window

Only an inner item moves to the window's content, never the Menu itself: a Row or Column marks a
hidden child `culled` (not drawn, no pointer events) and clears that only while it is still its
child, so a Menu that left one while hidden took the keyboard and never showed. `WindowDialog`
still moves itself: don't declare one inside a positioner (ScrollBox's and PanelCard's children are).
`scrimDismisses: false` keeps it open on a scrim press (a question holding a job). A SettingsRow
naming a file sets `titleElide: Text.ElideMiddle` so the extension stays.

## Controls

- `Tint` is a `RoundedBox` filled with the foreground: `level` (hover, resting fill) follows on
  `stateMs`, `firm` (pressed, chosen, active, keyboard cursor) is drawn at once; the higher wins.
  A theme change snaps every Tint: only `level` eases. Text colour fades stay `Behavior`s.
  `ChoiceTint` is the one chosen/hover/cursor look of a row, tile or cell (neutral, never
  accent); `ListRow.held` its cursor. `ListRow.clickModifiers` holds the keys held at its last click.
- Button: primary is accent with bg ink at 600, hover shade 1.08, 14 px in; plain is bare until
  hovered, 4/8 px in; `tone: "danger"` turns the label red (Status tones); icon is 24 px square with SMALL corners. Disabled controls fade as one picture.
- Button, GlyphButton, CheckLine and Tiles take Tab focus, show `FocusRing` (fg at `focusRingAlpha`,
  2 px; accent stays for "on"), press on `ListKeys.activates` (CheckLine: Space), set `Accessible` role,
  name (Button: text, else `tip`) and press; `activeFocusOnTab: false` where a panel's keys own Tab or Space (media, lens, composer).
- RowGroup: one Tab stop over the ListRows inside it, found by walking its children on a key
  (nothing kept). Entering focuses the selected row, else the first; Up/Down/Home/End move,
  Enter/Space click, Menu/Shift+F10 emit the row's `menuAsked(x, y)` at its lower left, Shift+Tab leaves; `moved(row)` lets the owner scroll. A focused ListRow
  draws as its cursor; outside a group it takes no Tab. Panels set a row's `Accessible.name`.
- Tile: fg at HOVER, twice on hover, solid fg when chosen with bg ink.
- Field: a search field keeps the clear icon's room while hidden; its text sits 1 px lower
  (`translateY(0.5px)`); the hero's images keep 6 px to their right.
- Slider: laid out 6 px above, 2 at the sides, trough 9 px down. A press on the trough warps
  the knob there. Not focusable: the keys belong to the OSD.
- SliderRow owns how a drag reaches core; a page only names the command. Values it hands out
  are snapped to `step` from `from` (`snappedValue` is the shown position snapped), and the knob
  holds the asked value through a HeldPick on the snapped `position`. `mode` names the way,
  from the callbacks set (`act` wins): `"live"`, `act: (value, done) => ...` runs while
  dragging through `NewestCall`; `"settle"`, `settle: (value, done) => ...` runs once when the
  drag is let go (a wheel move: once it rests), only for a changed value, for commands too
  costly per move. `SliderRest` times it, and `preview: value => ...` (only with `settle`) fires
  once the drag rests for `sliderRestMs`, and again on an unchanged let-go after a preview, so
  what the preview shows always ends where the knob was let go. `"still"` only emits `slid`.
- ColourPicker: a `Swatch` that opens `ColourMixer` (saturation-value plane, hue strip, hex
  field) in the window's `Menu` (`overChoices`), so it opens and closes as every menu does.
  `picked(colour)` fires only when a pick settles (a drag let go, a full hex entered), never per
  drag frame: callers send a command on it. The swatch shows the colour being mixed while open.
  A Swatch with `outline` draws a two-colour dot (fill, edge) and rings in the accent.
- ListKeys (singleton): `step(event)` is +1 for Down, Tab, Ctrl+J, Ctrl+N and -1 for Up, Backtab,
  Ctrl+K, Ctrl+P, else 0 (Launcher, Clipboard). `activates` is Space/Enter, `asksMenu` the Menu
  key or Shift+F10; `leaveBack(scope)` sends Shift+Tab to before a scope that is one Tab stop.
- Switch: `toggled` fires only when a user's flip goes ahead (after a yes, when it `asks`). It
  is controlled: it never writes `checked`, so the caller's binding stays the truth; a flip holds
  through a HeldPick on `checked`. A command-backed switch sets `act: (on, done) => ...` and hands
  `done` to its Core call; an `act` that bails without calling Core must call `done(false, null)`.
  `asks: (on, answered) => ...` (always with an `act`) puts a question between the flip and
  `act`: `answered(confirmed)` runs `act` or springs back. It hands `answered` to
  `ConfirmDialog.askWithAnswer` or `Menu.confirmWithAnswer`; a null `asks` acts at once.
  A switch with no state elsewhere keeps its own: `onToggled: on => checked = on`.
- PillRow is controlled the same way: a pick holds through a HeldPick on `chosen`. A
  command-backed row sets `act: (key, done) => ...` and hands `done` to its Core call. `picked`
  still fires on every pick.
- SettingsPage: the skeleton of a Settings page. SettingsApp sets its `title` and `glyph` from the section list and the page draws the one `PageTitle` above `head` (`titled: false` for Theme, whose preview carries it). It owns `contentWidth`/`inset`, `error` with the
  one red banner (under `head`, above the list), `run(verb, args, then)`, `runFor(thing, verb,
  args, then)` for rows that share a verb, and `launch(...)` (the same through `Launch.call`):
  `then(ok, reply)` on every reply, `Format.failure(reply)` in the banner only from the latest
  call on that thing (the verb, for `run`). The banner stays until the next call on its thing or
  another failure (`showFailure(thing, text)`). Rows sit in a column `contentWidth` wide at
  `inset` and fill it (`SettingsGroup`, `Header` by themselves; a text line is a `PageNote`);
  `head` (preview, title, search) is that wide; `titleTrail` sits at the end of the title's
  line, right-aligned with the column, at its own size (Activity's filter field); `aside` takes
  menus and dialogs. Below the rows: `settingsPaneBottom`, plus `saveBarRoom` while
  `saveBarShown` (SettingsApp binds it). Also the top margin and the scroll box (`scroller`,
  `reach`, `endReached`, `listShown`).
- MultilineField: no scrollbar. It draws its own caret blink; the input's own is hidden.
- SettingsRow: its hover fill rounds at a Group's
  ends; an inline-edited title keeps at most half the row. Disabled, only its
  words and value fade (controls fade themselves). Settings pages put rows in a `SettingsGroup`
  (at least `roomyRow` tall, `roomyRowRoom` around the words; details inherit it). Panels stay dense.
- InlineEdit puts its one inline `Field` in `slot` (a SettingsRow's `editSlot`, or any Item;
  changing `slot` mid-edit moves it) only while `editing`. `textAlign` 0/0.5/1: left/centre/right;
  `textSize` matches the words it replaces (Field's own `textSize`, default body).
- ConfirmDialog is the in-window question before an action that disrupts something outside the
  window (Settings closing Steam). It moves itself to the window's content item on `ask()` so it
  dims the whole window; a quick yes/no about something in a panel stays a Menu under the control.
  `askBeforeDestroying` is the same question for what can't be undone (deleting forever,
  emptying the Trash): Cancel takes focus, so Enter keeps things, and the action is red.
  A question asked while another is open waits until that one closes (answered, dismissed or
  withdrawn), never replacing it, and keeps the text it was asked with (a count may be stale);
  the dialog is modal, so only window shortcuts can queue one. Every question answers through
  one channel, `askWithAnswer(heading, words, action, answered)`: `answered(false)` on Cancel,
  Escape, a scrim press or a withdraw; `ask` and `askBeforeDestroying` run `then` only on yes.
  `InlineConfirm` is the third case: a yes/no taking over a footer or bar in place (the picker's
  permanent delete and save-over). It owns the question, as ConfirmDialog does: `ask(words,
  action, then, back)`, `answer(confirmed)`, `withdraw()`, `forget()`, `asking`; `back` puts the
  keyboard back after an answer, and after a withdraw only if the confirm held it; `forget`
  drops the question and moves nothing. `askBeforeDestroying(heading, words, action, then)`
  matches ConfirmDialog's (one line, back to `focusHome`). Its questions are destructive: Keep is primary and takes
  the keyboard on `ask` (Enter keeps), the action is red, the question wraps (the owner sizes to
  `implicitHeight`). `UndoToast` is the in-window pill after an undoable action: an `Appear`
  rising from its bottom edge as SaveBar does, gone after `undoToastMs`.
- `WrappedName`: a file name over `lines` lines, cut in the middle (the extension stays).
  `Format.stemLength` (`.tar.gz` is one extension) backs `Field.selectStem`.
- Tip: 500 ms, or 60 ms while browsing within 500 ms of the last tip. The anchor is the widget
  grown by 4 px (MAX(4, cursor size 24 - 32)); over 56 px tall it is the cursor's square at the
  pointer less 4 instead; the tip hangs centred under it, pushed sideways to stay within 32 px
  of the pointer, flipped above or slid sideways when it doesn't fit. A tip shown without a
  pointer position takes the widget's middle. Its words wrap at 50 average characters and stop
  at 8 lines with an ellipsis (8 fits the bar's Claude list, the longest tip on purpose).
- Tip is an xdg_popup of the owner's window (`TipWindow`, Qt's `_q_waylandPopup*` window
  properties), so the compositor places it: a client can't know where its layer surface or app
  window sits on screen.
- BarModule and the calendar's months step through `WheelSteps`: whole notches of 120 step, and a
  touchpad's travel adds up to notches (QtWayland gives it 12 angle units per pixel, so a step
  per 10 px). Wheel up is -1. A changed glyph pops from 0.72, the first one doesn't. WheelSteps sits under a cursor-setting MouseArea, never
  inside it: Qt 6.12 shows the arrow of a MouseArea nested in the hovered one (even disabled),
  so the bar never showed the hand.
- A MouseArea's own `enabled` only stops its mouse handling; Qt 6.12 still shows its
  `cursorShape`, so every Settings row showed the hand. A MouseArea that sets its own `enabled`
  writes `cursorShape: enabled ? Qt.PointingHandCursor : undefined` (`undefined` unsets it, so
  what lies under it shows through). A MouseArea under a disabled parent, and any HoverHandler
  that is off or under an off parent, already shows the arrow.

## Cards fit their content

Popover and Sheet cards (the Presence's `fitsCard`) take a new size on `FIT` instead of jumping:
the Glass's box and its content are laid out at the new size at once, and only what is drawn
(shadow, blur region, face, `backdrop`) follows the springs, held at `holdAt` (a hung panel's top,
a floating one's bottom, a sheet's top; a hung panel whose width changes is hung again and
held at the point that stayed). While it moves the content is clipped to the drawn card less its
padding, which stays inside the rounded corners; at rest nothing is clipped (focus rings and
swiped cards may leave the content box). `fitFeel` (default `FIT`) is the springs' feel: a card
going back to a smaller size it had (the picker's save box) takes `LEAVE`. `settled` fires when the
springs come to rest: a card that should spring only for one change (the picker's grow and
collapse) turns `fitsContent` on for it and off on `settled`, and otherwise follows its size
directly. `PanelSlot.released` fires after the slot let go of its object (Main opens the next
queued pick from it: a fresh window, no remembered size). The layer surfaces don't change. A
floating Detach card's input region is its laid-out box, so for the ~0.3 s of a resize it
differs from the drawn card.
- A sheet stays where it opened (centred for the size it had then) and grows downward, moving up
  only as far as the screen's bottom makes it: centring on every new size moved the content the
  user was reading by half of each change. A `DisclosureLine`'s chevron points down and turns up
  (`TurnChevron.opensBelow`); a `FoldHeader`'s turns from right to down.
- Room-openers (Grow, Reveal, Swipe's fold, Arrive) already move what is under them; while one
  moves, the cards around it follow it exactly (`CardFollows`): a spring chasing a moving target
  lags ~40% and loses its overshoot (simulated). They keep their own feels. Grow animates its
  implicitHeight on purpose, so the card around it grows with it.
- Rejected: a rounded clip (layer + round.frag) while resizing (text softens in the layer; the
  padded content box never reaches the corners anyway); resizing the window per frame.

## Surfaces

- Glass is every floating surface; its shadow needs SHADOW_ROOM around it in its window.
- GlassFace is the material, one shader pass instead of stacked items. The fg hairline is drawn
  over the tint in the same pass, so the backdrop never shows under a translucent border. Menus and
  tips use it opaque (`ground: 1`): they sit inside other windows, where nothing blurs behind them.
- Popover `inUse` is open or still leaving. What fills the card (a panel's topics, a clock it
  follows) keys on it, not `isOpen`: `isOpen` turns false as the leave starts, and a topic
  dropped then empties its rows, so the card collapsed in place instead of leaving whole. `ui.shown` still follows `isOpen`.
- Popover `contentReady`: a panel names the topics that size its card (`sinks.ready && ...`), and
  open waits for them (one core round trip), or for `appearWaitMs` at most, before the first
  frame, so the card doesn't grow as its lists land. Keeping those topics subscribed while
  closed would cost core work for every panel nobody opens. `ui.shown` is set at open, not at
  the first frame, so core starts what it does only while a panel shows (Now Playing's lyrics)
  during that wait.
- Size an item from its own condition, never from `visible` (`height: hasNext ? h : 0`, not
  `visible ? h : 0`). `visible` is false while any ancestor is hidden, and Presence hides its
  content until the first frame of its fade, so such an item would lay out at 0 and pop in.
- Popover `placing`: a panel that must ask where it opens (the emoji picker) calls `placed()`
  in `opening`; the window shows then, or after `appearWaitMs`.
- Popover: a left press on another bar icon closes this panel and opens that one; on its own icon
  it only closes. One hung panel shows at a time: opening one (`HungPanels.opened`) closes the
  others whatever asked for it, since the press only reaches a panel whose surface is already
  mapped, and a second bar click before that, a key or a launcher row never does. A panel off the
  bar (`floating`) stays, and so does what is under a picker that doesn't hang (emoji, clipboard,
  launcher): it pastes into the field below. A press on any other output counts like one here
  (`pressedOutside`), a bar icon there included: while open it puts a click catcher on each,
  since its keyboard is exclusive and a press there would never reach it. A `floating` panel has
  none, so it stays. With the bar hidden the card hangs at its side's corner; under the bar's
  right half it is held by its right edge. `seenUntilGone`: the panel stays in `ui.shown` until
  its leave ends, for data core drops when it goes (clipboard history).
- Sheet and Frost: the frost is its own layer, drawn once; the sheet comes after its first frame
  or a fallback timer. Hyprland fades both layers on the way out (animate_leave False). Sheet
  closes on a press outside its card and hands keys out as `keyPressed`, as Popover.
  `Tokens.layerFadeMs` is Hyprland's fade of a layer: what must not be drawn under a fading
  sheet waits that long.
- Lightbox: the fixed point mapping the hero's rect b onto the source's rect s is
  o = (s - r b) / (1 - r), r = s.width / b.width, so Presence can grow it out of a point.
  A key other than Escape, Return, Enter and Space is handed to `keyPressed` (and still swallowed).
  Closing unmaps it with its frost, so they fade together (the card's leave outlasted the frost).
  `bright` asks core's display.boost; core restores the backlight unless it changed meanwhile.
  Growing out of a source only works from a layer surface: an app window can't learn where it
  sits on the output, so there `hero` stays unset and it grows from the centre. `showing`
  stays true until the fade ends.
- FocusAway: `left()` when Hyprland's active window changes to one that isn't the shell's
  (`hypr.active.pid` against `Shell.pid`): another window clicked, a workspace switched. Layer
  surfaces taking the keyboard don't change the active window, so a shell layer never trips it.
- Detach: off the bar its bottom edge stays where it was left, so what opens inside grows it
  upward, never past the bar; only the card takes the pointer (keyboard on demand, top layer).
  With "Throw windows" on (the `windows` topic), a let-go is a throw by mars-fling2snap's own
  rules (`Throw`, from `src/hypr/plugins/shared/mars_hypr`) inside the bar-free area inset by
  `Tokens.gap`: one spring along the straight path to the rest, as Hyprland moves a thrown
  window, not one per axis. A press catches it where it is drawn.
- AppWindow: Hyprland draws its corners, border, shadow and blur, and sizes it by title through
  window rules. Its ground is GlassFace at `glassAlpha` with no hairline (Hyprland's border is
  the edge); pictures and text on it stay solid, which Hyprland's whole-window opacity can't do.
  It follows Hyprland's `opaque` prop through `hypr.active` (SUPER+Backspace makes the ground
  solid too): it takes the value while focused and keeps it after, as only the focused window's
  prop is toggled (docs/adr/0005). Inner parts of an app window paint no full-bleed ground, or
  the glass is lost. Closing it only hides it. `open` on one already open brings it forward, and Hyprland's
  `focus_on_activate` takes the user to it across workspaces; SUPER+C is
  `open messages` for that, never `toggle`.
- AppWindow `cardOnly`: no full-window glass; the content draws its own Glass, Shadow and
  BlurArea, and Hyprland blurs only those (AppSurface `blurAreasOnly`). Such a window never
  changes its own size after mapping: its card grows inside the fixed box (the file picker),
  because Hyprland's resize stretches the old buffer and a min/max change re-centres it.
- Pictures (`FilePicture`, `ZoomablePicture`): `pictures/CONTEXT.md`. Asked from core near view
  (`CoreReplies`, `scroll/`'s `AskWhenNear` and `NearView`): `calls/CONTEXT.md`.
- `PlayControls`: play/pause, a `SeekBar` and the time left, for any player (seconds).
  `ResizeGrip` starts the compositor's interactive resize on press. `ColumnGrip` sits at the
  foot of a column's divider: a drag asks for `size` plus the drag (`all` while Alt is held),
  a double-click asks for a fit; the owner clamps through `ColumnFit`. `ScrollGrid` is the
  GridView twin of ScrollList; both give `itemAt(index)` (a made delegate or null), e.g. the
  rect a Lightbox grows from. Neither has the item view's own key cursor (`keyNavigationEnabled`
  off): once a clicked row holds focus, keys reach the view before its owner, and the view's
  Up/Down moved its hidden `currentIndex` and scrolled to it (the file browser jumped to the
  top). The owner keeps the cursor and calls `reveal`, which jumps (`positionViewAtIndex`,
  Contain): reveals follow the keyboard cursor, and a glide trailed a held arrow by rows.
  `WindowPage.below` is the height of the bar above the page; a page with nothing above it
  (Properties) leaves it 0 and sits `appSide` from the top, as from the sides.
  `WindowListPage` is `WindowPage`'s twin for a page that is one long list (Dictation's history,
  400 rows over 7 days): a ScrollList with `header` and `footer`, so only the rows in view are
  made, not every row with its app icons on each open.

## Card frame, headers, empty and error states

- Every popover card is a `PanelCard { cardWidth }` (outer width), children go inside, and
  `contentWidth` is the inner width. `padding` is 10 (`Tokens.pad`); Power alone passes
  `Tokens.cardPad` (16). `Tokens.cardFrame` is the frame's width for code that must know a
  card's size before it exists (Emoji's placement).
- `Header` is every section and title row: `role` ("header", or "title"/"headline" for a panel's
  own title), `trail` for the controls on the right, `inset` (`Tokens.rowInset`, 0 where the
  content has its own 16 px padding, as in Power). `Footer` has the same `inset`, and
  `tone: "danger"` for the red line; no caller sets its colour.
- `EmptyState` is every "nothing here" and "unavailable": `text`, an optional `glyph` or
  `picture` (a Component, Claude's sleeping mascot), `tone: "danger"` for failures (red text, an
  alert glyph when none is given). With no glyph or picture it is a short block (padding
  `emptyInline`, the failure's own alert glyph included); with one it is a page-sized state
  (`emptyAbove`).
- `QuietLine` is a state the page still works through (offline, showing saved content): glyph
  and secondary text, no colour, `shown` grows it in on `GLIDE` and fades it on `FADE`; `above`
  is the gap it brings when the content below has its own top padding.
- Every panel with `Pages` navigates the same way. `enter(name)` goes one page deeper and records
  the page it came from as that page's `backTo`; `stepBack()` (Escape and the Back button) returns
  there, false on "main"; `home()` goes to main; `startAt(name)` is what a panel does when it opens
  (`backTo` is main). Pages only go deeper, so a page never sits twice on the way back. Each page
  keeps its own `backTo`, so the Back label of a page sliding out doesn't change mid-slide. The
  label is the `backName` of the page Back returns to (its `title` unless set, as Sound's "Input"),
  or the panel's `mainName` for main. A panel handles its own first steps (a pairing ask, a search
  query) and then returns `pages.stepBack()`. State a page shows is cleared on `pageLeft(name)`, once
  that page is off screen, not when the move starts.

## Blocked tiles, disclosure lines, stacked glyphs

- `Tile.blocked` is the reason a tile can't work. It fades as one picture at `disabledAlpha`,
  takes no press, and still takes hover and Tab focus, so the reason shows as its tooltip on
  either: a disabled item would hide the very tip that says why.
- `DisclosureLine` is a clickable meta line (glyph, words, `TurnChevron`) that folds a `Grow`
  open (`GLIDE`); the chevron turns on `FIT`. `FactRow` is one fact under it (glyph, name,
  value, an optional level).
- `BatteryMark`: green with a bolt while charging, never red then. Red only when low or
  critical and draining; at critical the outline is tinted too. The fill never draws thinner
  than `batteryFillLeast`, so 1-7% still reads. The bolt is outlined in the ground colour so it
  shows over the fill and the empty part alike.
- `StackedGlyph` draws one glyph in front of another with a gap cut around the front one. The
  bar is translucent, so the gap can't be painted in a ground colour: the glyph behind is drawn
  as two clipped pieces (left of the cut, and above it to the right), as crisp as a plain glyph
  and with no layer. The cut is rectangular around the front glyph's ink.
- `AppBadge`: an app's icon at the large badge's size, a large glyph badge when there is no icon,
  and a small badge on its lower right corner (`authMarkOverhang` past the edge) saying what it asks.
- `Badge` places its glyph by the font's own line box (ascent + descent), not `centerIn`: Qt
  rounds a Text's height up (14.28 → 15 at 11 px), so centring lands on a half pixel and the
  glyph sits about 1 px high. The glyph turns about its centre while `turning`.
- `DropCover` turns any area into a drop target while `live`: an accent tint and edge, a pill
  naming the target, and "Drop to send to NAME" while the drag is over it.
  A bar icon that takes drags through a shelf sets `BarModule.dropReady`.
- `CarriedPicture` is what a file drag shows above the pointer: up to three of the carried
  `files` fanned as a see-through stack, an accent badge counting them ("4 files", "folders",
  "items" when mixed) and the first name in a pill. Without a `Drag.imageSource` the Wayland
  drag has no icon. It draws off stage while `wanted` and grabs itself; the owner binds
  `Drag.imageSource: url`, `Drag.hotSpot: hotSpot` and holds `Drag.active` until `ready`: the
  icon is fixed when the drag starts, so it carries no move/copy sign. Thumbnails still loading
  get `waitMs`. The owner binds `files` only while lifting.
- An item drawn through `layer.enabled` sets `PixelSnap.active` with it (src/design/CONTEXT.md):
  on a half device pixel its text draws with doubled and dropped columns. The offscreen rig
  shows layers shifted and clipped at fractional scale; judge layers on a headless output.
- `TipHover { text }` as a child of any item gives it a Tip on hover; it is the only way to make a tooltip (never call `Tip.hover`/`Tip.leave` yourself). Empty text shows none, so a conditional tip is a binding (`text: truncated ? full : ""`) and multi-line text is `\n` in the binding. `muted` hides it for the rest of a hover once true (bind it to a press), `pinned` keeps it up without hover (keyboard focus). It anchors at the pointer on tall items. Button and GlyphButton take `tip` instead (also their accessible name).
- `SecondaryTap { onAsked: (x, y) => ... }` is the only way to give an item a right-click action (a menu, a secondary verb): right button on a mouse or touchpad, a long press on a touchscreen. A bare `TapHandler { acceptedButtons: Qt.RightButton }` is wrong: buttons don't filter touch, so it takes every finger tap. `holds: false` where the hold already means something else (Files ticking) or the row clicks through a `MouseArea`, which still clicks when a hold lets go.
- A state topic's array arrives whole on every change, and a Repeater given a new array makes
  every delegate again (a panel full of them empties and refills for a frame, which the blur
  behind it shows as a flicker). `KeyOrder.follow(keys)` keeps one row per key, moving,
  adding and removing only what changed; delegates look their data up by `key`.
  `ReflowColumn` is a Column whose rows glide to new places and fade in (`slideMs`). Its move
  also fades to 1: a move starting while a row still fades in cancels the fade, and the row
  would stay at whatever opacity it had.
- `PresetRows` is the shared save/forget/reorder logic of a named preset list (`prefix`, `run`, `menu`, `names`, `chosen`, `own`).

## Timed switches

Anything that can be on for a while (Do Not Disturb, Stay Awake) is a `TimedPill`: the pill turns
into 1, 2, 4, 8 h and ∞, and while on it shows "Until 4:30 pm" (core keeps the end as wall-clock
seconds). The choices fold back on Esc, a tap elsewhere in the card, the switch changing, or the
panel closing.

## Gauges, split bars, sortable columns

Made for Settings > Activity; any page showing levels or a table of rows can opt in.
- `RingGauge` is a `FillRing` (an `Arc` level with its number inside) and three lines beside it.
  The ring turns orange above `hotAbove`. Its first value jumps, later ones glide, so nothing
  fills from zero when a page opens.
- `LevelHistory`: a caption line (caption left, `readout` right, set by the page) over a
  `LevelTrace` of `levels` on a fixed 0 to 1 scale, newest at the right edge, `span` samples
  across the width, so a short history starts part-way. It doesn't glide between samples: a new
  one shifts it. Hovering gives `hoveredIndex` (-1 off the trace or left of the first sample);
  the crosshair and dot sit on that sample by plain bindings and fade on `stateMs`. The pointer
  never repaints the curve: `LevelTrace` works out the sample on its own signal.
- `LeaderRow`: a `ListRow` 28 px tall naming who leads a measure: label left, a small icon or
  glyph, the name (elided) and its amount right. No name shows a quiet "—" at the same height.
  It overhangs its column by its `padX` so the words line up with the column's edges.
- `NamedValue`: a "sub" name left and its value right in fg, tabular, elided first.
- `SplitBar`: parts (`name`, `value`, `text`, `look`: strong, medium, light, hatched, plain) laid
  side by side by share, with a legend that lists every part, also those at 0. Edges glide on
  `GLIDE` when the values change; a part at 0 keeps its delegate at zero width. `Hatch` is a Canvas drawn at the part's
  target width and clipped by the gliding part, so it repaints only when the target, size or
  colours change; it rounds its own ends, so a hatched last part keeps the bar's corners.
- `ShareBar`: a label, its percent and an accent `LevelBar` gliding on `GLIDE`.
- `ProgressLine`: the thin accent bar of something still arriving, a `LevelBar` that glides on
  `GLIDE` and starts where it is when made. `RingButton`: a small tappable `ProgressRing`,
  gone with the ring at progress -1.
- `ColumnCells` is a row's right-aligned number columns (fixed `cellWidth`, an optional
  caption under a number) and an end slot for a switch or button. Rows put it in their `trail`;
  `SortHeads` uses the same component for its labels, so header and rows line up. A row without
  a detail chevron (a nested child row) sets `chevronRoom`. `SortHeads` sticks to the top of
  the Flickable it is given (`within`) by a Translate, over the rows that pass under it; a
  second press on the sorted column is the caller's to undo. `busy` puts a spinner over the end
  control (made inert) or, with none, at the row's end.
- `Grow.feel` is the spring it opens and closes on (default `GLIDE`), the same both ways: two
  springs under a chevron turning on `FIT` read as two speeds. A close never shows an
  overshoot, since the height stops at 0. `SettingsRow.growFeel` passes it to the row's detail;
  Activity rows and groups use `FIT`. `SettingsRow.fadeTrail: false` makes `faded` dim only the
  lead, words and chevron, so a switch in the trail stays at full strength.
- `FoldHeader`: a section header that folds what follows it (the caller's `Grow`); its chevron
  turns on `FIT`. Hover brightens its words and chevron, with no ground: a tinted bar touching
  the card under it reads as a separate card.
- `Resorted`: a Translate for a repeated row that glides (`GLIDE`) from its old place when its
  model index changes. A move caused by a size change above it (a `Grow`) doesn't glide.
