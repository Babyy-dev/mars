# qml/session

Core's side: INTERFACE 3.16.

- Lock comes first so an Enter right after CTRL+ALT+DELETE is the harmless choice.
- A pick sends its command `Tokens.layerFadeMs` after the sheet closes: Hyprland fades the
  sheet and its frost out as layers, and the locker or the shutdown screen must not be drawn
  under them.
- The pointer moves the one highlight (hover chooses).

- Activity is last, so the numbers 1 to 5 keep their meaning. It opens Settings on that page
  (`settings.open {page: "activity"}`) after the same fade as the others.
