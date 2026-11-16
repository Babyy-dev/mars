# qml/calendar

`src/mars-legacy/mars_shell/panels/calendar/panel.py` is the spec. Core reads the calendars and
makes every line that depends on the clock (`calendar`, `calendar.list`,
`calendar.events/FROM/TO` for the 42 days on screen, refreshed each second while it shows).

- `gridDays` is `calendar.Calendar().monthdatescalendar`: Monday first, run on to six weeks.
- A month grid's cell is 47 px: min-height 40 plus 3 above and 4 below (GTK's min-height is the
  content's).
- Removing a calendar or cancelling a timer takes two clicks on its x; the first arms it for 3 s.
- Keys: arrows a day or a week, Page Up and Down a month, Home today, Escape on the Calendars
  page goes back.
