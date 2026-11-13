"""The launcher's command line: what a timer runs (timers.py). No GTK.

  python3 -m mars_shell.panels.launcher ring ID            ring timer ID (its systemd unit runs this)
  python3 -m mars_shell.panels.launcher snooze KIND LABEL  set it again, 5 minutes on
"""

import sys

from . import timers

args = sys.argv[1:]
if len(args) == 2 and args[0] == "ring":
    timers.ring(args[1])
elif len(args) == 3 and args[0] == "snooze":
    timers.snooze(args[1], args[2])
else:
    print(__doc__, file=sys.stderr)
    sys.exit(2)
