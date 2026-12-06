# Devices: panel, bar icon, drop shelf

The UI for mars-link devices. Topics and verbs are in `core/INTERFACE.md` 3.1k; how core
builds them is in `core/daemon/src/modules/link/CONTEXT.md`.

## What core does, not the UI

- `link.devices` is computed only while `ui.shown` has `devices` (the panel, while open) or
  `devices.shelf` (the shelf, while it exists). Each sets its own name, so closing one doesn't
  stop the topic for the other. Becoming shown makes core ask every device for fresh info.
- A transfer's second line (`detail`) and the bar tooltip come ready-made; sizes do not:
  the UI words `storage_free` ("82 GB free"), storage of total, temperature, the link
  (`Format.linkName`, `Tokens.linkGlyph`) and a transfer's size (when `sized`) with
  `Format.bytes` / `Format.bytesOf`, adds when it ended (`Format.recent`: "5 min ago", "at
  22:04", "Yesterday 22:04"), and joins parts with " · ". A finished row names no device (size and
  time); a running one does. Long file names wrap to two lines.
- Webcam and Microphone go to one device at a time; core enforces it. Tiles and switches show
  the topic and keep no local state while a command is out.
- Device `screen` and `face` are the arrangement module's own records, copied as they are, so
  the panel head, the shelf's tiles and folded marks, and Arrangement draw a device the same
  way and turn it the same way (`DeviceOutline`). Both are null for a device that never told
  its screen; the outline then draws the fallback phone shape, plain.

## Bar icon

- `bar/DevicesModule.qml` in a Loader, the bar's `devices` item (`BarItems`), left of VPN, active only while
  `link.bar` has a glyph: without a linked device nothing of it exists.
- The icon is `design/RingedGlyph`: a glyph inside `design/ProgressRing`, which is the only
  ring drawing (the shelf tiles use it too). The glyph shrinks while a transfer runs so the
  ring has room. Several linked devices (`glyph` "devices") draw a phone standing in front of
  a portrait tablet outline (`StackedGlyph`).
- `link.bar.finished` is a count since core started. The icon pops when it grows, and only
  while the bar window is visible, so a bar that comes back doesn't replay old pops.

## Panel

- One section per device, separated by space only: `DeviceHead` (picture, name, battery line,
  the summary line that folds the details open), the details (storage, temperature, model,
  under the text column, never the connection again), then five tiles: Sound, Camera, Mic,
  Extend, Pointer. Then Transfers. Clear shows once any row has finished.
- Pictures share one height: `DeviceOutline` fits the device into a fixed
  `devicePictureWidth` x `devicePictureHeight` box, so a phone is tall and narrow, a tablet
  wide, and every text column starts at the same x.
- Sections follow `link.devices` by key (`KeyOrder`), so a change (a tile pressed, a battery
  tick) updates the sections in place instead of making them again; making them again
  flickered the panel's blur. A device moving between in reach and out of reach glides
  (`ReflowColumn`), its tiles and summary line grow or fold (`Grow`), the battery and "Last
  seen" lines crossfade and the dimming fades. Which sections are open is kept in
  `DevicesBody.opened` by key.
- A tile that can't work is greyed with the reason as its tooltip (`Tile.blocked`), worded by
  `Format.blocked` from the device's `blocked` code. A tile that is on is never blocked, so
  it can always be turned off (Extend while the device couldn't start it again). The pointer
  is the exception: its "on" is only a wish, so blocked shows greyed and off ("route": no
  cable or Bluetooth way in), and lights up again by itself once a way is there.
- Pointer sharing is per device and is the same switch as Settings > Arrangement's "Share
  pointer and keyboard": the tile calls `arrangement.device {id, pointer}`, never a `link`
  verb; there is no panel-wide switch.
- Fields core may not send yet degrade: no `reachable` means reachable, no `blocked` means
  nothing blocked, no `temperature`/`hot`/`pointer`/`seen` means not shown or off.
- A device out of reach (`reachable` false) shows its picture and name dimmed and "Last seen
  ..." instead of the battery line; no summary, details or tiles. Its ⋯ menu has only Forget.
- Looking again: an out-of-reach device's picture is the button (`link.look {key}`, tip "Look
  again"), marked by an undimmed accent `Badge` with the refresh glyph on its lower-right corner.
  While its `look` is "looking", accent rings leave the picture (`LookRings`), the badge's glyph
  turns and the seen line reads "Looking…"; "not_found" reads "Not found · Last seen …"
  (`Format.seenOrLook`). Core owns the state and its 20 s end (link/CONTEXT.md, "Looking
  again"); Settings > Phones & Tablets reads the same `look` from `link` and shows a round
  refresh `GlyphButton` before Remove… instead.
- The ⋯ menu: "Send Files…" closes the panel first, then sends `link.send {key}` with no urls:
  core opens the portal's file chooser, as with `vpn.import`, since a picker opened from an
  overlay layer would sit behind it. "Forget This Device" asks again in a second menu before
  `link.forget {key}`.
- While a sendable drag is active (`drag` topic) each reachable section is a drop target
  (`DropCover`); a drop sends what `DroppedThings` reads from it, as the shelf does. The shelf
  stays away while the panel is open, so the two never stack under the icon.
- Transfer rows: `sending`/`receiving` show a bar and a cancel button
  (`link.cancel_transfer {id}`; plain `link.cancel` is the pairing cancel). A row with a
  `path` (a received `done` file) opens on click (`handlers.open`, as the explorer opens a
  file), drags out as a `text/uri-list`, and has two icon buttons:
  Copy (`fileops.clip` + `Shell.offerFiles`, as the explorer copies, so a picture also pastes
  as an image) and Show in Folder (`link.reveal {id}`). A received file has no name while it
  runs; the row says "Incoming File". The list scrolls past `Tokens.transferListMax`; core
  keeps every row until Clear, so the panel must not grow with it.
- Not shown on purpose: battery health, signal strength, a panel-wide
  Send Files button.

## Drop shelf

- `ShelfWhileDragging` makes `Shelf` (an overlay layer surface under the Devices icon) while
  `drag.active && drag.sendable` and a device is linked, and holds it until the send ends.
- The shelf opens full for 2 s, then folds away entirely (no tab: a drop target behind it must
  stay reachable). While the drag lasts, the bar icon wears the drop-target tint
  (`BarModule.dropReady`). The shelf unfolds again only when the pointer reaches the icon
  (`iconGrace` around it), stays while the pointer is within `stayPx` of the shelf or a tile
  holds the drag, and folds when it moves off. Do not grow on nearness alone: heading for
  anything near the corner would bring it back over the target.
  The pointer comes from the `drag` topic's `x`, `y`
  (global layout px, from the mars-drag plugin), made local with the shelf's output in
  `hypr.monitors`. The input region is only the drawn card (`setInputItems`), so a drop
  anywhere else reaches the app under it. Taking input over a wider zone to see the
  pointer would swallow drops into apps near the corner.
- Only a tile takes a drop; the card's padding refuses it. Folded, the card is hidden, so the
  input region is empty. Devices out of reach get no tile.
- The `drag` topic's end (plugin → core → ui socket) can beat Hyprland's own Wayland drop to
  the shelf. So while a tile holds the drag (`DropShelf.holdsDrag`, from its `DropArea`'s
  enter/exit/drop), the end of the drag does not close the shelf; it waits for that tile's
  drop or leave. Closing on the topic alone refused every drop as "not live".
- A drop sends `link.send {key, urls}` or `{key, text}`. When a file or an image is sent, the
  shelf follows the newest new `sending` transfer for that key in `link.devices` and ticks
  its ring when that row is `done`.
