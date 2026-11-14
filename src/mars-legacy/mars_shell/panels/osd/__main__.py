"""mars-osd without mars-shell (bin/mars-osd runs this when the host isn't there): the
action still happens, with no pop-up.

  mars-osd volume up|down|+N|-N|mute      speaker volume (up/down: 5%)
  mars-osd mic mute                       turn the microphone off/on
  mars-osd brightness up|down|+N|-N       screen brightness (up/down: 5%)
  mars-osd player next|previous|play-pause
  mars-osd show ICON TEXT                 a theme icon and a line of text
  mars-osd level ICON N MAX               a level in steps (keyboard backlight)
"""

import sys

from .actions import ACTIONS, act


def cli(args: list[str]) -> int:
    if args[:1] == ["--daemon"]:  # the pop-up is mars-shell's now
        return 0
    if not args or args[0] not in ACTIONS:
        print(__doc__.split("\n\n")[1].rstrip(), file=sys.stderr)
        return 2
    for _ in act(args):
        pass
    return 0


if __name__ == "__main__":
    sys.exit(cli(sys.argv[1:]))
