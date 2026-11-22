# ui/tests

Checks and measurements.

## Motion parity (must stay exact)

- `springcheck.cpp` + `springcheck.py`: ui/feels.json against today's shared/spring.py (same
  names, same numbers, LEAVE_LIMIT_MS too), then the C++ maths (src/motion/springmath.cpp)
  against spring.py's, curve by curve. The C++ side gets the feels as arguments
  (`NAME RESPONSE DAMPING ...`) so it builds without Qt:
  `c++ -O2 -std=c++20 tests/springcheck.cpp src/motion/springmath.cpp -o SC && python3 -I
  tests/springcheck.py SC`. Each curve steps at 120 Hz and at 60 Hz, the first frame at 1/60 s,
  as the frame clock does; a line is overshoot %, settle ms, then the value at 50/100/200/300
  ms.
- `themecheck.py REPO_ROOT`: the feels.json reader mars-theme uses against
  spring_easing over the Python shell's spring.py: the same CSS `linear()` easing for every spring. The 1 ms step is one spring.py sub-step.

## Arrangement snap (must stay exact)

- `snapcheck.cpp` + `snapcheck.py`: `Snap`'s maths (src/arrangement/snapmath.cpp, no Qt) against
  core's `core/daemon/tests/fixtures/arrangement/snap.json`, the same cases core's own copy is
  tested on, so the slot the page shows is where core keeps the screen:
  `c++ -O2 -std=c++20 -Isrc tests/snapcheck.cpp src/arrangement/snapmath.cpp -o SN && python3
  -I tests/snapcheck.py SN`. Never edit the fixture to make it pass.

## Columns view widths

- `columncheck.cpp`: `ColumnFit`'s maths (src/design/columnmath.cpp, no Qt): a fit is the
  longest name plus the row's room, a dragged width rounds to a pixel, both clamped between
  least and most:
  `c++ -O2 -std=c++20 -Isrc tests/columncheck.cpp src/design/columnmath.cpp -o CC && ./CC`.

## Measurements (rerun when the host, PanelSlot or a panel's model changes)

- `panelmem.py`: smaps_rollup PSS and private (clean + dirty) at 1 s (bar only, before the warm
  panels are made) and 4 s (bar + warm), then each panel open / closed / released. Start it
  right after the ui. Private counts shared-library pages that no other process maps, so it
  moves with what else runs on the machine (another Qt Quick process shares Qt's pages):
  compare runs taken side by side, not against old numbers.
- `firstopen.py`: a panel's open time from the front-door datagram (as a key binding sends it)
  to two ends. *Mapped*: Hyprland's `openlayer>>mars-PANEL` event, the compositor has the first
  buffer. *Presented*: the ui's
  `timing PANEL present1` lines (wp_presentation, MARS_UI_TIMING=1); the earliest of them
  counts, because the compositor drops a first frame that a second replaced before the refresh.
  Cold rounds wait out the release (run the ui with MARS_UI_RELEASE_MS shorter than
  `--release-wait`). The OSD is opened by its event (a message pop-up) and closes by itself.
  `--python`: the Python dev host, mapped times only.
- `typinglat.py`: from a run of Drive's `typebench` (MARS_UI_TIMING=1), each key's time to the
  first presented frame carrying its `q<gen>` mark (the typed text) and `r<gen>` mark (core's
  rows for it). `--gtk` reads the Python bench's records (t and presented, in µs).
