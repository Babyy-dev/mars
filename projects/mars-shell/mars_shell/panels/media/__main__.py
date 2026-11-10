"""mars-media's command line (bin/mars-media runs this for anything but a toggle).

  mars-media waybar          stream the bar module as JSON (and serve the lock screen)
  mars-media play-pause | next | previous
                             act on the player the bar shows
"""

import sys


def cli(args: list[str]) -> int:
    if len(args) == 1 and args[0] in ("play-pause", "next", "previous"):
        from .common import control  # (no gi: a scroll on the bar is a quick one-shot)
        return control(args[0])
    if args == ["waybar"]:
        from .bar import waybar
        return waybar()
    print(__doc__.split("\n\n")[1], file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(cli(sys.argv[1:]))
