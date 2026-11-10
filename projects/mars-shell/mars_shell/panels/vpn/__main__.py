"""mars-vpn's command line (bin/mars-vpn runs this for anything but a toggle).

  mars-vpn up [PLACE]         connect: a server name, or "Mullvad/SE", "Mullvad/SE/Stockholm"
  mars-vpn down               disconnect
  mars-vpn toggle             up if down, down if up
  mars-vpn import FILE...     add WireGuard configs, .conf or .zip (asks for your password)
  mars-vpn remove NAME...     delete servers (asks for your password)
  mars-vpn killswitch on|off  block everything outside the tunnel while a VPN is meant to be up
  mars-vpn auto on|off        connect by itself on Wi-Fi that isn't trusted
  mars-vpn trust|untrust [SSID]   (default: the current Wi-Fi)
  mars-vpn status             one line
  mars-vpn waybar             the bar module (follows the file the daemon writes)
  mars-vpn daemon             the background half (mars-vpn-daemon.service)
"""

import sys

from .files import import_files, remove_profiles
from .network import current_wifi
from .places import describe, target
from .state import load_state, log, save_state
from .tunnel import connect, connect_to, disconnect, set_killswitch, set_trusted, status, tunnel


def cli(args: list[str]) -> int:
    cmd, rest = (args[0], args[1:]) if args else ("", [])
    if cmd == "daemon" and not rest:
        from .daemon import Daemon
        return Daemon().run()
    if cmd == "waybar" and not rest:
        from .waybar import waybar
        return waybar()
    if cmd == "status" and not rest:
        s = status()
        print(s["kind"] + (f": {describe(s['name'])}" if s["name"] else ""))
        return 0
    err = None
    if cmd in ("up", "toggle") and len(rest) <= 1:
        if cmd == "toggle" and (load_state().get("profile") or tunnel()):
            err = disconnect()
        elif rest and "/" not in rest[0]:
            err = connect(rest[0])
        else:
            key = rest[0] if rest else target()
            err = connect_to(key) if key else "No servers yet: mars-vpn import FILE"
    elif cmd == "down" and not rest:
        err = disconnect()
    elif cmd == "killswitch" and rest in (["on"], ["off"]):
        err = set_killswitch(rest[0] == "on")
    elif cmd == "auto" and rest in (["on"], ["off"]):
        save_state(auto=rest[0] == "on")
    elif cmd in ("trust", "untrust") and len(rest) <= 1:
        ssid = rest[0] if rest else current_wifi()
        if not ssid:
            err = "Not on Wi-Fi; name the network"
        else:
            set_trusted(ssid, cmd == "trust")
    elif cmd == "import" and rest:
        names, err = import_files(rest)
        if names:
            print(f"Added {len(names)} server{'s' * (len(names) != 1)}")
    elif cmd == "remove" and rest:
        err = remove_profiles(rest)
    else:
        log(__doc__.split("\n\n")[1])
        return 2
    if err:
        log(f"mars-vpn: {err}")
    return 1 if err else 0


if __name__ == "__main__":
    sys.exit(cli(sys.argv[1:]))
