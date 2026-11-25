# qml/bar

`src/mars-legacy/mars_shell/panels/bar/panel.py` is the spec.

`Bar` is the layer surface; `BarFace` is everything drawn in it, with its topics, so the
Settings preview shows the same bar. Bar keeps what belongs to a live output: the lock state,
three-finger swipes and registering the modules as panel anchors.

- The bar reads topics' data, not their readiness: while core restarts the last state stays drawn
  (INTERFACE 2.8), and a topic core doesn't publish yet is empty, which hides its part.
- Any mouse button on the clock opens the calendar, and any button on the recording pill stops
  the recording (no hand cursor there), as today.
- Claude's tooltip times are refreshed by core only while the tooltip shows,
  hence `claude.tooltip` in `ui.shown` on hover. A right click jumps to the session at the top.
- The media title's wheel takes every step: down is next, up previous.
- The CPU tooltip is asked of core as the pointer comes (`power.cpu_now`).
- Workspaces sit centred and are pushed aside if the ends would overlap them, as GTK's CenterBox.
- The small gaps around the Claude, battery and recording parts copy today's CSS margins.
- Three-finger swipes move the workspace pill only on the focused monitor's bar.
- Workspaces (`workspaces.py` is the spec): one pill under the active label. Its front edge
  leads (`LEAD`) and its back edge trails (`TRAIL`), so it stretches while it goes and gathers
  when it arrives; the active slot widens by `workspaceActiveExtra` and the slot it left narrows (`GLIDE`).
  The label's colour turns exactly where the pill is (`pill.frag`).
- Positions are kept relative to the strip's centre. The strip is centred in the bar, so a slot
  coming or going re-centres it; the pill stays where it is on screen while it heads for its new
  place (`workspaces.py` shifted its edges by half the width change for the same reason).
- A three-finger swipe moves the pill with the fingers on `TRACK`, and the pill keeps an active
  slot's width while it slides between the two slots' centres.
- The file jobs icon (`FileJobsModule`) exists only while `fileops.summary` counts a job or one is
  asking: a `RingedGlyph` with the overall fraction, orange while a job waits for an answer. Its
  panel is `panels/fileops/FileJobs`, which follows `fileops.jobs` only while in use.
- While Stay Awake is on (`power.awake`), the battery's glyph becomes a still `CoffeeCup` filled
  to the battery level, with no charging mark (the user found the bolt beside the cup noisy); the
  tooltip adds when Stay Awake ends. The steaming cup is the Power panel's.
