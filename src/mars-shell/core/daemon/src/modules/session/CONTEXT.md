# session: the read side

Whether the screen is locked, and sleep and resume. Nothing here touches PAM, the locker,
hypridle or logind's state.

## Where "locked" comes from

- The compositor: Hyprland's `hyprland_lock_notifier_v1` (the protocol hypridle follows), spoken
  over a Wayland connection of our own with the wire format written out in `lock_notifier.rs`
  (a handful of messages, so no libwayland). It follows any ext-session-lock locker: mars-ui's,
  or hyprlock when the ui isn't there. `compositor_locked` is this one alone: a ui that starts
  while it is on (a crash, a deploy while locked) takes the lock over.
- Or a locker connected to core shows its `lock` surface (`ui.shown`).

The conversation: `wl_display.get_registry` + `sync`; when the sync's callback is done, bind the
notifier (version 1) and ask for a notification object; then its `locked` (0) and `unlocked` (1)
events, `locked` at once if the session is already locked. The object ids are fixed (display 1,
registry 2, callback 3, notifier 4, notification 5) because nothing else is ever created. No
surface, no seat, no input. A protocol error or a hang-up ends it.

State `compositor`: `notifier` while following it; `none` with no Wayland display (not tried
again), a compositor without the notifier (asked again after 5 min), or between tries (5 s).

## Sleep and resume

logind's `PrepareForSleep` on the system bus (true: going to sleep, false: woke up), a signal
only; nothing is asked of logind. On resume: `resumed` (ms timestamp) and the event
`session.resumed {ts}` on channel `session.events` (one name space for topics and channels, so
not `session` as INTERFACE 2.5 had it).

## Acting

`session.lock|sleep|logout|reboot|poweroff|hibernate` run the program the Python's session panel
ran, detached (own session, stdio on /dev/null, reaped by core) and answer `{}` once it started:
`mars-screen-lock` (the Python ran `loginctl lock-session`, whose lock had no motion), `mars-sleep`, `uwsm stop`,
`systemctl reboot`, `systemctl poweroff`, `systemctl hibernate` (no panel button). No
confirmation step: the menu is the confirmation, and the ui sends after its 160 ms fade.
`denied` in observe mode; `--allow session` lets them act.
