# Side by side

Probes that compare a running core against today's Python on this machine, read-only.
Run from `core/` with `python3 -I sidebyside/NAME.py`.

## compare_clipboard.py

A test-profile core (`--modules clipboard --observe`, its own dir and scratch cache) is told the
picker shows; its `clipboard.items` are compared field by field with clipboard.py's
load_items() and make_row's text (make_clipboard.py's describe()) over the real history, both
only reading it. Contents are never printed: a difference shows the item's id, the field, and
whether each side had a value. Everything it starts is stopped at the end.

## compare_launcher.py

`python3 -I sidebyside/compare_launcher.py [ROUNDS]` (default 3, 5 s apart): a core's
`launcher.things` against today's settings.py `Settings(...).things()` on this machine, both
only reading. `MARS_CORE_BIN` picks the core's build folder.

The core is a test-profile one of its own (`--observe`, its own dir) with the modules the
Things come from (wifi, bluetooth, audio, display, vpn, power, media, inbox) and the launcher,
told by a ui connection of its own that the launcher shows. The Python side is settings.py
over read-only stand-ins for the bar's clients: iwd's and BlueZ's object managers (no
auto-start, no agent), the WirePlumber client (never sets), the VPN bar file, the media
players with their runtime files copied to a scratch dir (as media_probe.py), sysfs and the
state files as they are. Left out: Do Not Disturb (core's notify would need a bus name of its
own; its rows are a plain copy of notify.dnd, held by the goldens) and the inbox's chats (the
Python's come from the bar's feed; compare_inbox_read.py holds core's inbox.recent).

Printed: per round the number of Things on each side and, for a difference, the source and the
field that differs, never the values (network, device, place and song names are private).

## compare_calendar.py

`python3 -I sidebyside/compare_calendar.py`: a test-profile core (`--modules calendar
--observe`, its own dir; it reads the real `~/.config/mars/calendars` and
`~/.cache/mars/calendars`, nothing is downloaded) is asked for the whole window, 62 days per
`calendar.events/FROM/TO` topic, and compared day by day with `events.gather(fetch=False)`:
each event's key, start, end, all-day, colour, link. Titles and links are never printed: a
difference shows the day and a hash of the event's key. Stopped at the end.
