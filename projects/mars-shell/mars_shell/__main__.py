"""python3 -m mars_shell [WORDS...]: hand the words to the running host, else become it.

Sending first, before importing GTK, keeps this path quick when mars-shell-send (the C
client) isn't built yet.
"""

import os
import socket
import sys
from pathlib import Path

SOCKET = Path(os.environ.get("XDG_RUNTIME_DIR") or f"/run/user/{os.getuid()}") / "mars-shell.sock"


def send(words: list[str]) -> bool:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_DGRAM)
    try:
        s.sendto("\0".join(words).encode(), str(SOCKET))
        return True
    except OSError:
        return False
    finally:
        s.close()


args = sys.argv[1:]
if send(["ping"] if args in ([], ["--daemon"]) else args):
    sys.exit(0)

from .host import main  # noqa: E402

sys.exit(main(args))
