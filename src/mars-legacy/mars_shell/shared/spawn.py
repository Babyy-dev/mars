"""Starting programs from the host: on their own (a new session, no stdio of ours), so
they outlive it and a restarted host doesn't take them along. No GTK."""

import shutil
import subprocess
import sys


def launch(*argv: str, app: bool = False) -> bool:
    """Start a program (app: as an app of the session, in its own systemd scope, through
    uwsm-app; argv[0] may then be a desktop entry ID, "firefox.desktop" or
    "firefox.desktop:new-window"). False if it couldn't be started."""
    if app and shutil.which("uwsm-app"):
        argv = ("uwsm-app", "--", *argv)
    try:
        subprocess.Popen(argv, start_new_session=True, stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        return True
    except OSError as e:
        print(f"mars-shell: {argv[0]}: {e}", file=sys.stderr, flush=True)
        return False


def copy(text: str) -> None:
    """Put text on the clipboard (wl-copy forks and keeps serving it on its own)."""
    try:
        subprocess.run(["wl-copy", "--", text], stdin=subprocess.DEVNULL, timeout=2)
    except (OSError, subprocess.SubprocessError) as e:
        print(f"mars-shell: wl-copy: {e}", file=sys.stderr, flush=True)
