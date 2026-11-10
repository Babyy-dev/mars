"""mars-emoji's command line (bin/mars-emoji runs this for anything but a toggle).

  mars-emoji --build-data path/to/openmoji.csv   rebuild data/emoji.tsv (see __init__.py)
  mars-emoji --update-kitchen                    fetch the Emoji Kitchen mashup list
"""

import sys

from .data import build_data, update_kitchen

args = sys.argv[1:]
if args == ["--update-kitchen"]:
    update_kitchen()
elif len(args) == 2 and args[0] == "--build-data":
    build_data(args[1])
else:
    print(__doc__, file=sys.stderr)
    sys.exit(2)
