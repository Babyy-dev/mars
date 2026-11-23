# qml/session

`src/mars-legacy/mars_shell/panels/session.py` is the spec. Core's side: INTERFACE 3.16.

- Lock comes first so an Enter right after CTRL+ALT+DELETE is the harmless choice.
- A pick sends its command `Tokens.layerFadeMs` after the sheet closes: Hyprland fades the
  sheet and its frost out as layers, and the locker or the shutdown screen must not be drawn
  under them (session.py waited LAYER_FADE_MS the same way).
- The pointer moves the one highlight (hover chooses), as the Python grabbed focus on enter.

- Activity is last, so the numbers 1 to 5 keep their meaning. It opens Settings on that page
  (`settings.open {page: "activity"}`) after the same fade as the others.

## Missing from core

`session.lock`, `session.sleep`, `session.logout`, `session.reboot`, `session.poweroff` (no
arguments) are not built: a dev core answers `denied`, any other `unavailable`. What they run
today: `mars-screen-lock`, `mars-sleep`, `uwsm stop`, `systemctl reboot`,
`systemctl poweroff`, detached.
