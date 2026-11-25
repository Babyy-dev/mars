# qml/design: what the code can't show

The Python under `src/mars-legacy/mars_shell/shared/` (tokens.py, theme.py, rows.py, motion.py,
menu.py, marquee.py, elastic.py, swipe.py, detach.py, frost.py, lightbox.py, window.py) is the
spec. Numbers here were measured against today's GTK pixels unless the note says otherwise.
Other notes: MOTION.md (PanelSlot memory, elastic, gestures, wheels, Pager, Zoomable), PARTS.md
(Now Playing, conversation, pick lists, lens, overview, call stage, lock screen, Settings parts).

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
- `scroll/`: scrolling, elastic edges, wheels, paging, zoom.
- `drag/`: swipes, reordering, drops (`DropZone`; `bare` keeps only its drop and light), moving and detaching cards.
- `motion/`: things arriving, leaving, growing and moving.
- `status/`: spinners, progress, gauges, badges, counts, state dots, curves.
- `pictures/`: avatars, rounded and recoloured pictures, wallpapers, QR codes.
- `parts/<surface>/`: the parts only one big surface draws (media, chat, call, voice, lock,
  lens, overview, devices, settings, demo); PARTS.md has their notes. A part a second surface
  starts using moves up to the shared folder it fits.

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
- The switch knob was GTK's 100 ms ease-out; it became a springy one (2026-11-17), so it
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
  incoming one on screen) from where it is, never snapping back; the ease restarts (GTK's stack).
- Pages move `pageShift` (60 px) and fade, not a full width as GTK's stack slid: it takes a
  web prototype's push (2026-11-17). The leaving page keeps its own height while it fades, so a
  taller one is cut by the card, not by Pages.
- Arrive starts at 0.4 of its size, not 0.01 as motion.py does (DESIGN-RULES 2: never from
  nothing). Not yet seen with real messages (inbox is P3e).
- Presence draws its content as one cached texture while it moves, as the Python drew a picture:
  re-rasterising text at every scale costs frames and memory. The texture spans `shadowRoom`
  around the card, because a layer only holds its item's rect: a Glass shadow outside it was cut
  off while moving and appeared once the card settled. It snaps into place once within half a
  pixel and slow, as the springs' tail would keep it up ~300 ms longer. The compositor's blur
  stays on while entering and leaving until half faded (motion.py's stand-ins; BlurArea reads `blurGate`).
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
`confirm(item, verb, heading, fn)` is the one way to ask before a destructive action: a single red
choice under `item`, and a row with a `held` property stays highlighted while it is open (the menu
clears `held` when it closes).

## Status tones

One vocabulary for status colour: `"on"` (accent), `"attention"` (orange), `"danger"` (red), else
quiet. `Tokens.tone(name, quiet)` is the only mapping; StateDot `tone`, SettingsRow `subTone`
(`subError` is `"danger"`), Badge `tone`, and `Txt` role `"danger"` all use it. A SettingsRow
`destructive` row has a red title.

## Shake

`Shake` is the wrong-password wobble (`play()`, `offset`): the Polkit card and the lock field both
translate by its `offset`, kicked at `Tokens.shakeKick`.
Only an inner item moves to the window's content, never the Menu itself: a Row or Column marks a
hidden child `culled` (not drawn, no pointer events) and clears that only while it is still its
child, so a Menu that left one while hidden took the keyboard and never showed. `WindowDialog`
still moves itself: don't declare one inside a positioner (ScrollBox's and PanelCard's children are).
`scrimDismisses: false` keeps it open on a scrim press (a question holding a job). A SettingsRow
naming a file sets `titleElide: Text.ElideMiddle` so the extension stays.

## Controls copied from GTK

- `Tint` is a rectangle filled with the foreground: `level` (hover, resting fill) follows on
  `stateMs`, `firm` (pressed, chosen, active, keyboard cursor) is drawn at once; the higher wins.
  A theme change snaps every Tint: only `level` eases. Text colour fades stay `Behavior`s. `ChoiceTint`
  is the one chosen/hover/cursor look of a row, tile or cell (neutral, never accent); `ListRow.held` its cursor.
- Button: primary is accent with bg ink at 600, hover shade 1.08, 14 px in; plain is bare until
  hovered, 4/8 px in; `tone: "danger"` turns the label red (Status tones); icon is 24 px square with SMALL corners. Disabled controls fade as one picture.
- Button, GlyphButton, CheckLine and Tiles take Tab focus, show `FocusRing` (fg at `focusRingAlpha`,
  2 px; accent stays for "on"), press on `ListKeys.activates` (CheckLine: Space), set `Accessible` role,
  name (Button: text, else `tip`) and press; `activeFocusOnTab: false` where a panel's keys own Tab or Space (media, lens, composer).
- RowGroup: one Tab stop over the ListRows inside it, found by walking its children on a key
  (nothing kept). Entering focuses the selected row, else the first; Up/Down/Home/End move,
  Enter/Space click, Menu/Shift+F10 emit the row's `menuAsked(x, y)` at its lower left, Shift+Tab leaves; `moved(row)` lets the owner scroll. A focused ListRow
  draws as its cursor; outside a group it takes no Tab. Panels set a row's `Accessible.name`.
- Tile (theme.py `.tile`): fg at HOVER, twice on hover, solid fg when chosen with bg ink.
- Field: a search field keeps the clear icon's room while hidden (Gtk.SearchEntry); its text sits
  1 px lower (CSS `translateY(0.5px)`); the hero's images keep 6 px to their right.
- Slider: laid out as GTK lays out a Gtk.Scale (6 px above, 2 at the sides, trough 9 px down). A
  press on the trough warps the knob there. Not focusable: the keys belong to the OSD.
- ListKeys (singleton): `step(event)` is +1 for Down, Tab, Ctrl+J, Ctrl+N and -1 for Up, Backtab,
  Ctrl+K, Ctrl+P, else 0 (Launcher, Clipboard). `activates` is Space/Enter, `asksMenu` the Menu
  key or Shift+F10; `leaveBack(scope)` sends Shift+Tab to before a scope that is one Tab stop.
- Switch: `toggled` fires only when the user flips it, as Gtk.Switch's state-set. It is
  controlled: it never writes `checked`, so the caller's binding stays the truth. A flip shows at
  once. A command-backed switch sets `act: (on, done) => ...` and hands `done` to its own
  Core.call as the reply (or as `then` of `run()`/a wrapper). A failed reply re-syncs it to
  `checked` (the topic is the truth); after a success the flip stays until `checked` changes
  (core doesn't promise the topic changes before the reply). Replies of an older flip and other
  commands are ignored. An `act` that bails without calling Core must call `done(false)`.
  `holdFlip` keeps the flip until the caller calls `snapBack()` (a confirm dialog in between).
  A switch with no state elsewhere keeps its own: `onToggled: on => checked = on`.
- SettingsPage: the skeleton of a Settings page. SettingsApp sets its `title` and `glyph` from the section list and the page draws the one `PageTitle` above `head` (`titled: false` for Theme, whose preview carries it). It owns `contentWidth`/`inset`, `error` with the
  one red banner (under `head`, above the list), `run(verb, args, then)` (clears the error, calls
  core, `then(ok, reply)`, shows `failure(reply)` when refused), the top margin and the scroll box
  (`scroller`, `reach`, `endReached`, `listShown`). Children are the list's rows; `head` is the
  fixed top (preview, title, search); `aside` takes menus and dialogs, which are not rows.
- MultilineField: no scrollbar (GTK's EXTERNAL policy). Caret draws GTK's blink; the input's own is hidden.
- SettingsRow: the half-pixel offset is rows.py's even-row fix; its hover fill rounds at a Group's
  ends (GTK clips to them); an inline-edited title keeps at most half the row. Disabled, only its
  words and value fade (controls fade themselves). Settings pages put rows in a `SettingsGroup`
  (at least `roomyRow` tall, `roomyRowRoom` around the words; details inherit it). Panels stay dense.
- ConfirmDialog is the in-window question before an action that disrupts something outside the
  window (Settings closing Steam). It moves itself to the window's content item on `ask()` so it
  dims the whole window; a quick yes/no about something in a panel stays a Menu under the control.
  `askBeforeDestroying` is the same question for what can't be undone (deleting forever,
  emptying the Trash): Cancel takes focus, so Enter keeps things, and the action is red.
  A question asked while another is open waits until that one closes (answered, dismissed or
  withdrawn), never replacing it, and keeps the text it was asked with (a count may be stale);
  the dialog is modal, so only window shortcuts can queue one.
  `InlineConfirm` is the third case: a yes/no taking over a footer or bar in place (the picker's
  permanent delete and save-over). It owns the question, as ConfirmDialog does: `ask(words,
  action, then, back)`, `answer(confirmed)`, `withdraw()`, `forget()`, `asking`; `back` puts the
  keyboard back after an answer, and after a withdraw only if the confirm held it; `forget`
  drops the question and moves nothing. Its questions are destructive: Keep is primary and takes
  the keyboard on `ask` (Enter keeps), the action is red, the question wraps (the owner sizes to
  `implicitHeight`). `UndoToast` is the in-window pill after an undoable action: an `Appear`
  rising from its bottom edge as SaveBar does, gone after `undoToastMs`.
- `WrappedName`: a file name over `lines` lines, cut in the middle when too long (the extension
  stays). `Format.stemLength` (`.tar.gz` is one extension) backs `Field.selectStem`.
- Tip copies GTK 4.24's gtktooltip.c: 500 ms, or 60 ms while browsing within 500 ms of the last
  tip. The anchor is the widget grown by 4 px (MAX(4, cursor size 24 - 32)); over 56 px tall it is
  the cursor's square at the pointer less 4 instead; the tip hangs centred under it, pushed
  sideways to stay within 32 px of the pointer, flipped above or slid sideways when it doesn't
  fit. A tip shown without a pointer position takes the widget's middle. Its words wrap at 50
  average characters (GTK's max-width-chars 50) and stop at 8 lines with an ellipsis (GTK has
  no limit; 8 fits the bar's Claude list, the longest tip on purpose, and stops a pasted prompt
  filling the screen).
- Tip is an xdg_popup of the owner's window (`TipWindow`, Qt's `_q_waylandPopup*` window
  properties), so the compositor places it: a client can't know where its layer surface or app
  window sits on screen, so a tip on screen coordinates landed elsewhere for anything not at the
  output's top-left.
- BarModule and the calendar's months step through `WheelSteps`: whole notches of 120 step, and a
  touchpad's travel adds up to notches (QtWayland gives it 12 angle units per pixel, so a step per
  10 px, as GTK's DISCRETE scroll controller). Wheel up is -1, as GTK's dy < 0. A changed glyph
  pops from 0.72, the first one doesn't. WheelSteps sits under a cursor-setting MouseArea, never
  inside it: Qt 6.12 shows the arrow of a MouseArea nested in the hovered one (even disabled),
  so the bar never showed the hand.
- A MouseArea's own `enabled` only stops its mouse handling; Qt 6.12 still shows its
  `cursorShape`, so every Settings row showed the hand. A MouseArea that sets its own `enabled`
  writes `cursorShape: enabled ? Qt.PointingHandCursor : undefined` (`undefined` unsets it, so
  what lies under it shows through). One under a disabled parent item, and any HoverHandler
  whose own `enabled` or whose parent's is off, already falls back to the arrow.

## Cards fit their content

Popover and Sheet cards (the Presence's `fitsCard`) take a new size on `FIT` instead of jumping:
the Glass's box and its content are laid out at the new size at once, and only what is drawn
(shadow, blur region, face, `backdrop`) follows the springs, held at `holdAt` (a hung panel's top,
a floating one's bottom, a sheet's middle; a hung panel whose width changes is hung again and
held at the point that stayed). While it moves the content is clipped to the drawn card less its
padding, which stays inside the rounded corners; at rest nothing is clipped (focus rings and
swiped cards may leave the content box). `fitFeel` (default `FIT`) is the springs' feel: a card
going back to a smaller size it had (the picker's save box) takes `LEAVE`. `settled` fires when the
springs come to rest: a card that should spring only for one change (the picker's grow and
collapse) turns `fitsContent` on for it and off on `settled`, and otherwise follows its size
directly. `PanelSlot.released` fires after the slot let go of its object (Main opens the next
queued pick from it: a fresh window, no remembered size). The layer surfaces don't change: Popover and Sheet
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
  it only closes. With the bar hidden the card hangs at its side's corner; under the bar's right
  half it is held by its right edge. `seenUntilGone`: the panel stays in `ui.shown` until its
  leave ends, for data core drops when it goes (clipboard history, clipboard.py's on_hide).
- Sheet and Frost: the frost is its own layer, drawn once; the sheet comes after its first frame
  or a fallback timer. Hyprland fades both layers on the way out (animate_leave False). Sheet
  closes on a press outside its card and hands keys out as `keyPressed`, as Popover.
  `Tokens.layerFadeMs` is Hyprland's fade of a layer (windows.lua `layersOut`): what must not be
  drawn under a fading sheet waits that long.
- Lightbox: the fixed point mapping the hero's rect b onto the source's rect s is
  o = (s - r b) / (1 - r), r = s.width / b.width, so Presence can grow it out of a point.
  `bright` asks core's display.boost; core restores the backlight unless it changed meanwhile.
  Growing out of a source only works from a layer surface: an app window can't learn where it
  sits on the output, so a lightbox opened from one leaves `hero` unset and grows from the
  centre. `showing` stays true until the fade ends, so content bound to it doesn't swap mid-fade.
- FocusAway: `left()` when Hyprland's active window changes to one that isn't the shell's
  (`hypr.active.pid` against `Shell.pid`): another window clicked, a workspace switched. Layer
  surfaces taking the keyboard don't change the active window, so a shell layer never trips it.
- Detach: off the bar its bottom edge stays where it was left, so what opens inside grows it
  upward, never past the bar; only the card takes the pointer (keyboard on demand, top layer).
- AppWindow: Hyprland draws its corners, border, shadow and blur, and sizes it by title through
  window rules. Its ground is GlassFace at `glassAlpha` with no hairline (Hyprland's border is
  the edge). Inner parts of an app window paint no full-bleed ground of their own, or the glass
  is lost. Closing it only hides it. `open` on one already open brings it forward, and Hyprland's
  `focus_on_activate` takes the user to it across workspaces (seen 2026-11-19); SUPER+C is
  `open messages` for that, never `toggle`.
- AppWindow `cardOnly`: no full-window glass; the content draws its own Glass, Shadow and
  BlurArea, and Hyprland blurs only those (AppSurface `blurAreasOnly`). Such a window never
  changes its own size after mapping: its card grows inside the fixed box (the file picker),
  because Hyprland's resize stretches the old buffer and a min/max change re-centres it.
- `FilePicture`: a file's thumbnail, else the image itself when core says `image`, decoded
  off-thread at the cell's pixel size and never cached; else the kind's glyph; a folder row with `special` draws `Tokens.folderGlyph(special)`.
  A `large` one (Quick Look, preview, Properties) decodes the image itself even when a
  thumbnail exists: the shared cache's sizes stop at 512 px and Quick Look is wider, while one
  open item costs one decode. Rows and cells keep the thumbnail: decoding 48 full screenshots
  for an 18 px lead cost ~1.5 s of CPU and ~25 MB more to open the folder.
  Not cached unless `shared` (one picture another will ask for at the same size); `heldSize`
  shows that cached decode until its own is ready. No glyph while a picture is loading, only
  when there is none or it failed. A `large` one with `animated` plays an `AnimatedImage`
  (made only then) while it is on screen (`OnScreen.shown`).
  `PlayControls`: play/pause, a `SeekBar` and the time left, for any player (seconds).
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
  made. As a WindowPage's Repeater it made every row with its app icons on each open, +100 MB
  at the peak.

## Card frame, headers, empty and error states

- Every popover card is a `PanelCard { cardWidth }` (outer width), children go inside, and
  `contentWidth` is the inner width. `padding` is 10 (`Tokens.pad`); Power alone passes
  `Tokens.cardPad` (16). `Tokens.cardFrame` is the frame's width for code that must know a
  card's size before it exists (Emoji's placement); it overrides `height` when it must.
- `Header` is every section and title row: `role` ("header", or "title"/"headline" for a panel's
  own title), `trail` for the controls on the right, `inset` (`Tokens.rowInset`, 0 where the
  content has its own 16 px padding, as in Power). `Footer` has the same `inset`, and
  `tone: "danger"` for the red line; no caller sets its colour.
- `EmptyState` is every "nothing here" and "unavailable": `text`, an optional `glyph` or
  `picture` (a Component, Claude's sleeping mascot), `tone: "danger"` for failures (red text, an
  alert glyph when none is given). With no glyph or picture it is a short block (padding
  `emptyInline`, the failure's own alert glyph included); with one it is a page-sized state
  (`emptyAbove`). Settings pages still use `Txt { role: "empty" }`.
- `Pages.stepBack()` is Escape-back for every multi-page panel: false on "main", otherwise it
  emits `back()` as the back button does. A panel handles its own first steps (a pairing ask, a
  search query) and then returns `pages.stepBack()`.

## Blocked tiles, disclosure lines, stacked glyphs

- `Tile.blocked` is the reason a tile can't work. It fades as one picture at `disabledAlpha`,
  takes no press, and still takes hover and Tab focus, so the reason shows as its tooltip on
  either: a disabled item would hide the very tip that says why.
- `DisclosureLine` is a clickable meta line (glyph, words, `TurnChevron`) that folds something
  open; the chevron turns on `FIT` as SettingsRow's detail chevron does, and what it opens is
  a `Grow` (`GLIDE`). `FactRow` is one fact under it (glyph, name, value, an optional level).
- `BatteryMark`: green with a bolt while charging, never red then. Red only when low or
  critical and draining; at critical the outline is tinted too. The fill never draws thinner
  than `batteryFillLeast`, so 1-7% still reads. The bolt is outlined in the ground colour so it
  shows over the fill and the empty part alike.
- `StackedGlyph` draws one glyph in front of another with a gap cut around the front one. The
  bar is translucent, so the gap can't be painted in a ground colour: the glyph behind is drawn
  as two clipped pieces (left of the cut, and above it to the right), which keeps it as crisp
  as a plain glyph and costs no layer. The cut is rectangular around the front glyph's ink
  (an MDI glyph's 14 x 22 of its 24 grid for a phone).
- `Badge` places its glyph by the font's own line box (ascent + descent), not `centerIn`: Qt
  reports a Text's height rounded up (14.28 → 15 at 11 px), and centring that in an 18 px badge
  lands on a half pixel that snaps up, so the glyph sat about 1 px high (1.5 px at scale 1.6).
  MDI glyphs are centred on that line box, and the glyph turns about its centre while `turning`.
- `DropCover` turns any area into a drop target while `live`: an accent tint and edge, a pill
  naming the target, and "Drop to send to NAME" while the drag is over it.
  A bar icon that takes drags through a shelf sets `BarModule.dropReady` for the same tint and
  edge on its tile.
- `CarriedPicture` is what a file drag shows above the pointer: up to three of the carried
  `files` fanned as a see-through stack (front first), an accent badge counting them in words
  ("4 files", "folders" when all are folders, "items" when mixed), and the first name in a
  pill. A Qt Quick drag with no `Drag.imageSource` gives the Wayland drag no icon, so nothing
  moves on screen. It draws off stage while `wanted` and grabs itself; the owner binds
  `Drag.imageSource: url`, `Drag.hotSpot: hotSpot` and holds `Drag.active` until `ready`,
  because the icon is fixed when the drag starts: nothing in it can change mid-drag, which is
  why it carries no move/copy sign. Thumbnails still loading get `waitMs` before the grab goes
  without them. The owner binds `files` only while lifting, so rows don't track the choice.
- An item drawn through `layer.enabled` sets `PixelSnap.active` with it (src/design/CONTEXT.md):
  on a half device pixel its text draws with doubled and dropped columns. The offscreen rig
  (`QT_QPA_PLATFORM=offscreen`) draws with the software backend and shows layers shifted and
  clipped at fractional scale; judge layers on a headless output instead.
- `TipHover { text }` as a child of any item gives it a Tip on hover; it is the only way to make a tooltip (never call `Tip.hover`/`Tip.leave` yourself). Empty text shows none, so a conditional tip is a binding (`text: truncated ? full : ""`) and multi-line text is `\n` in the binding. `muted` hides it for the rest of a hover once true (bind it to a press), `pinned` keeps it up without hover (keyboard focus). It anchors at the pointer on tall items. Button and GlyphButton take `tip` instead (also their accessible name).
- `SecondaryTap { onAsked: (x, y) => ... }` is the only way to give an item a right-click action (a menu, a secondary verb): right button on a mouse or touchpad, a long press on a touchscreen. A bare `TapHandler { acceptedButtons: Qt.RightButton }` is wrong: buttons don't filter touch, so it takes every finger tap. `holds: false` where the hold already means something else (Files ticking) or the row clicks through a `MouseArea`, which still clicks when a hold lets go.
- A state topic's array arrives whole on every change, and a Repeater given a new array makes
  every delegate again (a panel full of them empties and refills for a frame, which the blur
  behind it shows as a flicker). `KeyOrder.follow(keys)` keeps one row per key, moving,
  adding and removing only what changed; delegates look their data up by `key`.
  `ReflowColumn` is a Column whose rows glide to new places and fade in (`slideMs`). Its move
  also fades to 1: a move starting while a row still fades in cancels the fade, and the row
  stays at whatever opacity it had (an invisible device section once left a hole in Devices).
- `PresetRows` is the shared save/forget/reorder logic of a named preset list (`prefix`, `run`, `menu`, `names`, `chosen`, `own`); `before` is left out when a preset moves to the end.

## Timed switches

Anything that can be on for a while (Do Not Disturb, Stay Awake) is a `TimedPill`: the pill turns
into 1, 2, 4, 8 h and ∞, and while on it shows "Until 4:30 pm". Core keeps the end as wall-clock
seconds, so the pill only formats it. The choices fold back on Esc, a tap elsewhere in the card,
the switch changing, or the panel closing.

## Gauges, split bars, sortable columns

Made for Settings > Activity; any page showing levels or a table of rows can opt in.
- `RingGauge` is a `FillRing` (an `Arc` level with its number inside) and three lines beside it.
  The ring turns orange above `hotAbove`. Its first value jumps, later ones glide, so nothing
  fills from zero when a page opens.
- `SplitBar`: parts (`name`, `value`, `text`, `look`: strong, medium, light, hatched, plain) laid
  side by side by share, with a legend that lists every part, also those at 0. Each part's edges
  glide on `GLIDE` (the rings' spring) when the values change; a part at 0 keeps its delegate at
  zero width, so the parts never get recreated and jump. `Hatch` is a Canvas drawn at the part's
  target width and clipped by the gliding part, so it repaints only when the target, size or
  colours change; it rounds its own ends, so a hatched last part keeps the bar's corners.
- `ShareBar`: a label, its percent and an accent `LevelBar` gliding on `GLIDE`; the number
  changes in place.
- `ProgressLine`: the thin accent bar of something still arriving (a file row, a job row), a
  `LevelBar` that glides on `GLIDE` and starts where it is when made. `RingButton`: a small
  tappable `ProgressRing` (hover and press tint, round), gone with the ring at progress -1.
- `ColumnCells` is a row's right-aligned number columns (fixed `cellWidth`, an optional
  caption under a number) and an end slot for a switch or button. Rows put it in their `trail`;
  `SortHeads` uses the same component for its labels, so header and rows line up. A row without
  a detail chevron (a nested child row) sets `chevronRoom`. `SortHeads` sticks to the top of
  the Flickable it is given (`within`) by a Translate, over the rows that pass under it; a
  second press on the sorted column is the caller's to undo. `busy` puts a spinner over the end
  control (made inert) or, with none, at the row's end.
- `Grow.feel` is the spring it opens and closes on (default `GLIDE`). One spring both ways: a
  close on another spring than the open, under a chevron turning on `FIT`, read as two speeds.
  A close never shows an overshoot, since the height stops at 0. `SettingsRow.growFeel` passes
  it to the row's detail; Activity rows and groups use `FIT` for a visible settle. `SettingsRow.fadeTrail: false`
  makes `faded` dim only the lead, words and chevron, so a switch in the trail stays at full
  strength (an off feature can still be turned on at a glance).
- `FoldHeader`: a section header that folds what follows it (the caller's `Grow`); its chevron
  turns on `FIT`, as a row's detail chevron does. Hover brightens its words and chevron, with no
  ground: a tinted bar touching the card under it read as a separate card.
- `Resorted`: a Translate for a repeated row that glides (`GLIDE`) from its old place when its
  model index changes. A move caused by a size change above it (a `Grow`) doesn't glide.
