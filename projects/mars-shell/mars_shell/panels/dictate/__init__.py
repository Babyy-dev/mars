"""The dictation pill: what the screen shows while mars-dictate listens and writes.

mars-dictate tells it what's happening over mars-shell's socket (its indicator.py; one
datagram each, no subprocess):

  send dictate state listening|loading|hands-free|working|muted|nothing-yet|failed
  send dictate level RMS      the mic's level, every 32 ms while listening
  send dictate live TEXT      the words so far (the steady ones: they only grow)
  send dictate learned HEARD MEANT
  send dictate done           the text went in: the check, then away
  send dictate hide           cancelled or nothing heard: away

It sits where the OSD does (bottom middle), never takes the keyboard or the pointer, and
lives on springs like everything else:
  - listening: the voice scrolling by as bars, the newest on the right, each one 65 ms of
    it: the real mic level, never a canned animation. The level is measured above the
    room's own noise, learned as it listens (mics and rooms differ by 20 dB), so silence
    is calm dots, breathing. A soft glow hugging the glass swells with the voice.
  - the words so far, after the bars: the pill widens for them, then the older ones
    slide off its left as new ones come in
  - getting ready (the speech model loading): the dots, dimmed, until it can hear
  - hands-free: wider, with a stop mark at its end; "Hands-free" shows for a moment
  - writing: the pill tightens, the bars sink to dots and a ripple runs through them
  - done: it gathers into a circle and draws a check, then sinks away
  - a message (muted mic, couldn't type, nothing to paste): the pill widens to say it; a
    failure gives a little shake

panel.py has the states and their springs, pill.py paints them.
"""
