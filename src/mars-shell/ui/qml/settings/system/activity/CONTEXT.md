# settings/system/activity: what the code can't show

- The page is `activity/ActivityView`, fed core's `activity` topic (core/daemon/src/modules/
  activity) by `ActivityPage`. It subscribes only while the page is on screen (`OnScreen.shown`;
  an empty topic name otherwise), not merely visible, which stays true on a hidden workspace:
  core samples while someone subscribes and for a minute after, so a short look away leaves
  no hole in the traces and a longer one starts them empty. The page keeps the last snapshot
  while hidden, so coming back shows it at once (no rings filling from zero, rows keep their
  open state) and the next snapshot glides from there.
- Rows come unsorted; the default order is the topic's. A column sorts at once, then re-sorts
  at most every `resortEveryMs` (`ActivityOrder`), so rows don't jump under the pointer; ties
  keep their place. Rows are kept per id (`KeyOrder`), glide to a new place (`Resorted`), and
  keep their open state across a re-sort.
- Share bars are the row's value over the summary's total in use (CPU %, memory used, GPU busy,
  measured watts); Power shows only with a meter. Rows, children and group totals never show
  per-row watts (a busy core was under-claimed by 56%, over the 15% bar): the Energy column is
  always the `energy_level` word. The summary's measured watts, the split bar and the info
  popover keep watts. With no meter (`energy.measured` false) the split bar gives way to one
  line and the info button hides.
- Sub line, first that applies: Off; "Needs X, which is off" (from `requires`, orange); core's
  `counted_in` ("core": "Counted in Mars core", cells show "—"); core's `detail`; else the
  page's own (accounts on, window count, a fixed line for Mars core and Shell). Each new field
  may be absent (an older core) and then falls through.
- A row's `pending` (starting, stopping, quitting, restarting) shows a spinner over its switch
  (or at the row's end) and in place of the detail's Quit or Restart buttons.
- Off rows dim their words, not their switch (`SettingsRow.fadeTrail: false`). Rows and groups open
  and close on `FIT` (`growFeel`, the group's `Grow.feel`), the spring their chevrons turn on.
- Turning off a feature an on feature `requires`, and Force Quit, both ask with `Menu.confirm`
  under the control (DESIGN-RULES 8: something that can't be undone asks in a menu, no dialog).
  The switch asks (`Switch.asks`, `Menu.confirmWithAnswer`), holds its flip meanwhile and springs
  back if the menu closes without the choice; the choice sends `with_dependents: true`, as
  decided when it asked.
- The energy info is the page's Menu with `overChoices` (`ActivityEnergyInfo`), its numbers live.
  Force Quit's confirm is the same Menu with `ActivityQuitInfo` over its one choice: the windows
  that close (at most six, then a count) and the row's `processes`, as they were when asked
  (a list remade every second rebuilt the sheet under the pointer).
- The filter field sits on the title's line (`SettingsPage.titleTrail`). The page takes focus when
  it is shown and enabled (a section coming back mid fade was never hidden), so a letter typed
  while nothing else takes text goes to the field (`ListKeys.typedLetter`, as the Store does).
  Escape clears it wherever focus is in the page, then gives focus back. `ActivityOrder.matches`
  keeps a row whose name or any child's name holds the text; a row kept only for a child opens
  while it is, groups unfold, and group totals are of the rows shown. Hidden rows stay made.
