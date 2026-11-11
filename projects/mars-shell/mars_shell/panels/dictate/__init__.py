"""The dictation pill: what the screen shows while mars-dictate listens and writes.

mars-dictate tells it what's happening over mars-shell's socket (its indicator.py; one
datagram each, no subprocess):

  send dictate state listening|loading|hands-free|working|muted|nothing-yet|failed
  send dictate level RMS      the mic's level, every 32 ms while listening
  send dictate live TEXT      the words so far, when the field can't show them (unused yet)
  send dictate learned HEARD MEANT
  send dictate done           the text went in: the check, then away
  send dictate hide           cancelled or nothing heard: away

It sits where the OSD does (bottom middle), never takes the keyboard or the pointer, and
lives on springs like everything else:
  - listening: a row of bars that are the real mic level, never a canned animation (silent
    is still dots, breathing). A voice starts in the middle and flows outward: each bar
    out from the centre shows the level a moment earlier. A soft glow behind the glass
    swells with the voice.
  - getting ready (the speech model loading): the dots, dimmed, until it can hear
  - hands-free: wider, with a stop mark at its end; "Hands-free" shows for a moment
  - writing: the pill tightens, the bars sink to dots and a ripple runs through them
  - done: it gathers into a circle and draws a check, then sinks away
  - a message (muted mic, couldn't type, nothing to paste): the pill widens to say it; a
    failure gives a little shake

panel.py has the states and their springs, pill.py paints them.
"""
