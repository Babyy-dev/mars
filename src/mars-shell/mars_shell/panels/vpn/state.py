"""Where things live, the state file, and the small helpers everything else uses."""

import json
import os
import re
import signal
import subprocess
import sys
import time
from pathlib import Path

from mars_shell.shared.spawn import launch

INDEX = Path("/var/lib/mars-vpn/profiles.json")  # written by /etc/mars/vpn-helper
HELPER = "/etc/mars/vpn-helper"
KS_MARK = Path("/run/mars-vpn/killswitch")        # written by /etc/mars/vpn-killswitch
NET = Path("/sys/class/net")
STATE_DIR = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state")) / "mars"
STATE = STATE_DIR / "vpn.json"
PLACES = STATE_DIR / "vpn-places.json"            # Mullvad hostname -> [cc, country, city]
RUN_DIR = Path(os.environ.get("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")) / "mars-vpn"
BAR = RUN_DIR / "bar.json"
PIDFILE = RUN_DIR / "daemon.pid"
DAEMON_CMDLINE = b"mars_shell.panels.vpn\0daemon"  # how poke_daemon() knows it's ours
NAME = re.compile(r"[A-Za-z0-9_=+.-]{1,15}")
MULLVAD_NAME = re.compile(r"[a-z]{2}-[a-z]{3}-wg-\d+")
NO_ACCESS = "No permission: run setup.sh, which installs mars-vpn's polkit rule."
NO_HELPER = "mars-vpn isn't set up here yet: run setup.sh first."

_is_daemon = False
_json_cache: dict = {}


def as_daemon() -> None:
    """In the daemon, saving state needn't poke the daemon."""
    global _is_daemon
    _is_daemon = True


def read_json(path: Path, default):
    """Parsed once per change of the file: the server list can be hundreds of entries,
    and the panel and the daemon look at it often. The same object comes back until the
    file changes, so callers can use it as a cache key (and mustn't change it)."""
    try:
        st = path.stat()
    except OSError:
        return default
    key = (st.st_mtime_ns, st.st_size)
    hit = _json_cache.get(path)
    if hit and hit[0] == key:
        return hit[1]
    try:
        value = json.loads(path.read_text())
    except (OSError, ValueError):
        return default
    _json_cache[path] = (key, value)
    return value


def load_state() -> dict:
    return dict(read_json(STATE, {}))


def save_state(**changes) -> dict:
    state = load_state()
    if not state and STATE.exists():
        try:
            json.loads(STATE.read_text())
        except (OSError, ValueError):
            # unreadable, not empty: keep it aside rather than writing over everything in it
            STATE.replace(STATE.with_name(f"{STATE.name}.unreadable-{int(time.time())}"))
    state.update(changes)
    state = {k: v for k, v in state.items() if v is not None}
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    tmp = STATE.with_suffix(f".{os.getpid()}.tmp")
    tmp.write_text(json.dumps(state, indent=1, ensure_ascii=False))
    tmp.replace(STATE)
    if not _is_daemon:
        poke_daemon()
    return state


def poke_daemon() -> None:
    """Tell the daemon something changed, so the bar follows at once (it sleeps otherwise)."""
    try:
        pid = int(PIDFILE.read_text())
        if DAEMON_CMDLINE in Path(f"/proc/{pid}/cmdline").read_bytes():
            os.kill(pid, signal.SIGUSR1)
    except (OSError, ValueError):
        pass


def quiet(cmd: list[str]) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)


def log(msg: str) -> None:
    print(msg, file=sys.stderr, flush=True)


def notify(title: str, body: str, icon: str = "network-vpn-symbolic", urgency: str = "normal") -> None:
    """A desktop notification (the daemon's; a panel in the host posts to the center
    directly). Not waited for: the host is the notification server, so waiting on
    notify-send from its own loop would wait on itself until systemd's watchdog hit."""
    launch("notify-send", "-a", "VPN", "-u", urgency, "-i", icon,
           "-h", "string:x-canonical-private-synchronous:mars-vpn", title, body)
