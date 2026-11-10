"""mars-power's command line (bin/mars-power runs this for anything but a toggle).

  mars-power mode NAME    low-power | quiet | balanced | performance
  mars-power limit N      stop charging at N% (50-100)
  mars-power full-once    charge to 100% this time; the limit comes back on unplug
  mars-power waybar       stream the bar's battery module as JSON
  mars-power daemon       the background half (mars-power-daemon.service)
"""

import sys

from .daemon import Daemon
from .system import MODES, log, set_full_once, set_limit, set_profile
from .waybar import waybar


def cli(args: list[str]) -> int:
    try:
        if args == ["daemon"]:
            return Daemon().run()
        if args == ["waybar"]:
            return waybar()
        if args == ["full-once"]:
            set_full_once(True)
            return 0
        if args[0] == "mode" and len(args) == 2 and args[1] in MODES:
            set_profile(args[1])
            return 0
        if args[0] == "limit" and len(args) == 2 and args[1].isdigit():
            set_limit(int(args[1]))
            return 0
    except OSError as e:
        log(f"mars-power: {e}")
        return 1
    log(__doc__.split("\n\n")[1])
    return 2


if __name__ == "__main__":
    sys.exit(cli(sys.argv[1:]))
