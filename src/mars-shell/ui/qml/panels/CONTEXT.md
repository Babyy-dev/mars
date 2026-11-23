# Panels ported in P3c: wifi, vpn, claude, dictate

The Python under `src/mars-legacy/mars_shell/panels/{wifi,vpn,claude,dictate}` is the spec.

## What core gives and what is still missing

- Wi-Fi reads `wifi`, `wifi.networks`, `wifi.saved`, `wifi.link` and the `prompts` list (a
  `wifi.passphrase` prompt is answered under its network's row with `prompt.answer`). The
  details page adds `wifi.details` to `ui.shown`, because core polls the link every 2 s only
  then; the hotspot page adds `wifi.hotspot` for the same reason (core polls the devices then).
- The hotspot page binds to the full `hotspot` state of INTERFACE 3.7 (`wifi.hotspot` only for a
  core without it). The doorbell (a notification per waiting device, Allow/Block) is core's.
  A hotspot name edit waits for core's answer (`InlineEdit.commit` returns null, then
  `resolve(why)`), because validation lives in core.
- VPN keeps two things locally while a command is out, as the Python did: the place being
  connected to (or "" while disconnecting) and the kill switch's wanted state. After the reply
  every line is core's again. "Add Servers…" closes the panel and calls `vpn.import {}`
  without paths: core is meant to open the portal's file chooser, since a picker opened from an
  overlay layer would be hidden behind it.
- The Claude pop-up only shows when core publishes `claude.popup`. Core decides when (covered,
  fullscreen, already asking at start); the ui only draws the rows it names.
- The dictation pill's state machine, timers and the level's noise floor are core's
  (`dictate.pill`, `dictate.level`); the springs and the painting are `design/parts/voice/VoicePill.qml`.
- The Dictation window binds to `dictate.history` (rows carry `day`, `sub`, `icons`),
  `dictate.words`, `dictate.snippets` and `dictate.settings`.

## Today's oddities copied

- A wrong Wi-Fi password is reported through the prompt's `note`, shown in red under the
  field, not as a row error.
- The VPN panel's pages all take the main page's height, so the card never resizes.
- The Claude panel never sends `claude.later` on open: core sees `claude` in `ui.shown`.

- Wi-Fi: `Wifi` is the popover (opening, closing, Escape); `WifiCard` holds the state, the
  pages and their actions, so the Settings preview shows the same card. `following` gates its
  topics as `inUse` did.

## Devices (mars-link)

The Devices panel, its bar icon and the drag-to-send shelf: `devices/CONTEXT.md`.

## File jobs (fileops)

`fileops/FileJobs` is the bar's panel of running copies, moves and deletes; `JobRow` and
`JobList` are shared with the explorer's details menu, so a job reads the same in both. A row
is a `SettingsRow` like the Devices panel's transfers: names, route, `ProgressLine`, amount and
time left (`eta` from core, never guessed), and a close button that sends `fileops.cancel`.
Rows come from the topic's `rows` model and a `shows` test hides the rest, so a row and its
close button stay the same item while the counters tick (a filtered `list` would remake them
every update and lose a press).
