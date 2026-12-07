# bar: how the bar looks, numbers its workspaces and places its items

Only the ui draws the bar, so core keeps the choices in settings.toml (`[bar]`) and publishes
them. The shape and the numbering are `Choice`s (modules/CONTEXT.md); `solid` is a bool. The icons are
`zero_icon.rs`'s list (key, name, glyph; the first is the default), published whole in the
topic so Settings draws its picker from it instead of a copy in QML; settings.toml keeps the
key, never the glyph, so a glyph can be redrawn without touching anyone's file. The icon is
kept on its own, so numbering from 1 and back brings it back. The numbering lives here and not
in `hypr`: that module reads Hyprland, this one keeps saved choices (as `windows` does).
- `hypr` follows this topic for the labels (`Numbering::of_bar`); the keys are Hyprland's: the
  Lua reads `[bar] numbering` at each config load, and core runs `eval
  mars_bind_workspace_keys()` after a numbering change, as the windows module re-runs its file.
  The Lua drops the binds it made last (their handles, kept in a global; an expired one's
  `remove()` does nothing), so no reload is needed: a reload would re-read monitors.lua and
  undo an arrangement trial. Unverified: rebound keys likely come last in `j/binds`, so until
  the next config load the Shortcuts page would list the two workspace rows at the end of
  their group. A failed eval leaves the choice saved and answers `failed`; the next config load binds it.
- The glyphs (checked against the GeistMono Nerd Font Propo files, every weight, and Nerd Fonts'
  glyph names for 2.1.0, 3.0.0 and 3.5.1): Octicons from the range Nerd Fonts kept at the same
  codepoints and names since 2.x (U+F400-F4A9; 3.0 renumbered only Material Design), plus the
  digit 0 and Mars Icons' mark. U+F405 is Octicons' "book", the label the bar always had.
  Left out: what the bar already means (bell, mail, plug, lock, key, gear, clock, camera,
  globe, shield), logos, and Octicons that changed drawing or place in 3.0 (paintcan became
  paintbrush at U+F48F; device-desktop moved).

## Shape and solidity (`shape.rs`)

`[bar] shape` is "full", "floating" or "islands" (default "full"); `solid` is a bool (default
true: today's opaque bar). `Look::in_effect` is the one place the old `background` is read: only
while neither new key is saved, opaque is full + solid, glass is full + not solid, islands is
islands + not solid (anything else, opaque). Once either new key is saved the old one is ignored
and a missing new key takes its default. `bar.set {shape}` / `{solid: bool}` saves BOTH keys
(the one not asked keeps its value in effect) and writes `background` as absent, so the first
change moves the file to the new keys without turning a glass bar solid. The topic
publishes `shape` and `solid`, never `background`.

## Places (`places.rs`)

Core, not the ui, turns the choices (`workspaces`: left, middle or right; `logo`: left or
right; the two item runs) into the `places` the bar is drawn from, so the live bar and the
Settings preview read one layout and never two copies in QML; turning items off will be a saved
choice too, and will reach the same derivation. The rules are the user's:
- The logo (`notifications`) sits only at the far left (first id of the first left group) or the
  far right (last id of the last right group).
- The two runs are apart only while the workspaces are in the middle (start items left, end
  items right). With the workspaces at one side, both runs are one group on the other side,
  start items first.
- The workspaces are always a group of their own: the strip's highlight is not a bar item's
  height, so the ui cannot draw it inside another item's pill. When the logo's end is the
  workspaces' end, the logo is a group of its own at the very end, outside the strip's group;
  otherwise it is the first or last id of the item group at that end. `Group` is `Strip` or
  `Items`, so the strip cannot share a group, and a run with nothing in it gives no group: the
  ui is never sent an empty pill.
- `hypr` reads only `numbering` and `zero_icon` from this topic, so a move leaves its labels as
  they were.
- `moved` (`places::moved`) compares what is in effect with the defaults, not what is
  saved: a file that names the default place or order is not moved. `bar.reset_places`
  removes the four keys rather than writing the defaults, so a later change of a default reaches
  everyone who never moved anything. For the same reason an order asked for that is the default
  one is saved as no order (`ItemRuns::entries` gives `Absent` for both keys).

## Item runs (`item_runs.rs`)

`ItemRuns` is the order of the items, as two runs: `start` (before the workspace strip) and
`end` (after it), kept in `[bar]` as two lists of ids. Its default (`START`, `END`) is the one
list of the ids that exist; the logo and the strip are not items and are never in a run. The two
ways in take two policies on purpose:
- Reading a saved file (`ItemRuns::in_effect`) is tolerant, since a hand-edited or older file
  must never break the bar or lose an item: unknown ids are dropped, an id listed twice keeps its
  first place (`start` is read before `end`), and a known id in neither list joins its default
  run after the saved ones. So a missing key reads as an empty list, and only one key saved
  gives the other run its default minus the ids already taken.
- A command (`ItemRuns::entries`, `bar.set {items}`) is strict: both lists, every id once, or
  `bad_request` with nothing written. The ui sends the whole order after a drag, so a short list
  is a ui bug to see, not one to paper over.
Both go through `known`, the one check that an id is an item.
