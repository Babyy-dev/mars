"""mars-launcher: SUPER+SPACE. Type, and what matches shows under the field, best first;
Enter opens it, Shift+Enter does a row's other thing (shown at its right), Alt+1..9 opens
the row with that number (holding Alt shows them). An app that's open has a dot under its
icon: Enter goes to its window, Shift+Enter opens another.

  firefox, vsc, frfx   apps (by name, keywords, initials, scattered letters), ranked by
                       how often and lately you open each; an app's own actions when the
                       query names them ("firefox private"); with nothing typed, the ones
                       you open most
  a window's title     its window, wherever it is (Enter goes to it)
  stow, code, job rish VS Code projects, by folder name, newest first ("code" alone lists
                       them); an open one goes to its window (projects.py)
  wifi off, airpods,   settings and devices, in whatever words: "turn off the wifi",
  bright 40, vpn sweden  "connect airpods", "mute", "pause", "dnd", "restart" (Enter twice).
                       Each row says what Enter will do, from how things are right now
                       (things.py reads the words, settings.py knows the things)
  tea 10m, timer 25,   a timer or a reminder: a length or a time, in any order, the rest
  call judy at 5,      its name; the row says when it rings ("Today at 17:00 · in 3 h")
  tomorrow 9am dentist before Enter sets it. "timers" lists the ones set ("cancel tea":
                       Enter twice). systemd keeps them (timers.py), so they cost nothing
                       while they wait and ring after a reboot or sleep (late, saying so)
  close window,        a key binding, by what it does (its keys at the row's right; Enter
  screenshot, how do   runs it on the window you were in). "shortcuts" lists them all.
  i float a window     Bindings with a description show (hypr's bindings/*.lua)
  2^10, 15% of 80      the answer (Enter copies it); 5 km to mi, 20 usd in inr: qalc
  #88c0d0, rgb(...)    the color
  right arrow, degree  a symbol, by its Unicode name (Enter copies it)
  ?query               search the web (also offered when nothing else matches)
  :sh command          run it (Shift+Enter: in a terminal)
  :def word            its definitions
  :de text, :en>fr t   a translation

It replaced anyrun and its plugins: the same card, place and keys, in the host.

  panel.py    the window: the field, the rows, the keys
  results.py  what a source returns (Result) and how text is matched
  apps.py     apps and open windows
  projects.py VS Code's projects, from its own workspace storage
  things.py   reading a query as nouns, verbs and a number; matching Things
  settings.py the settings and devices, from what the host already follows
  when.py     reading a length or a time out of words, and saying it back
  timers.py   timers and reminders: their rows, systemd timers, ringing (__main__.py)
  shortcuts.py key bindings, from `hyprctl binds`; run through hypr/shortcuts.lua
  calc.py     arithmetic (here) and conversions (qalc)
  extras.py   the web, the shell, colors, symbols
  lookup.py   the dictionary and translation (the network, on a thread)
"""
