"""The tunnel: what's up, connecting and disconnecting, and the kill switch.

A server is up when wg-quick@NAME is: its interface carries the config's name. The kill
switch is mars-vpn-killswitch@NAME (root/etc/mars/vpn-killswitch), one nftables table
that lets only that server's endpoint through.
"""

import os
import time

from .places import fastest, key_title, profile, resolve
from .state import INDEX, KS_MARK, NET, NO_ACCESS, load_state, log, quiet, read_json, save_state

VERIFY_FOR = 12      # s a fresh tunnel may stay silent before it's "not responding"


def is_wireguard(name: str) -> bool:
    try:
        return "DEVTYPE=wireguard" in (NET / name / "uevent").read_text()
    except OSError:
        return False


def tunnel() -> str | None:
    """The server whose interface is up (wg-quick names it after the config)."""
    try:
        up = [n for n in os.listdir(NET) if is_wireguard(n)]
    except OSError:
        return None
    if not up:
        return None
    names = {e.get("name") for e in read_json(INDEX, [])}
    return next((n for n in up if n in names), None)


def traffic(name: str) -> tuple[int, int, int, int]:
    """-> (rx bytes, tx bytes, rx packets, tx packets)"""
    stats = NET / name / "statistics"
    try:
        return tuple(int((stats / f).read_text()) for f in ("rx_bytes", "tx_bytes", "rx_packets", "tx_packets"))
    except (OSError, ValueError):
        return (0, 0, 0, 0)


def bypassed(name: str) -> bool:
    """A tunnel meant to carry everything (a default route of its own, in wg-quick's table)
    that traffic doesn't take: its routing rules are gone. systemd-networkd deletes rules it
    didn't make whenever it reconfigures a link (root/etc/systemd/networkd.conf.d stops that);
    this catches it happening some other way. Split tunnels (no default route) never count."""
    for family, probe in (("-4", "1.1.1.1"), ("-6", "2606:4700:4700::1111")):
        full = quiet(["ip", family, "route", "show", "table", "all", "default", "dev", name])
        if full.returncode or not full.stdout.strip():
            continue
        via = quiet(["ip", family, "route", "get", probe])
        if via.returncode == 0 and f" dev {name} " not in via.stdout.replace("\n", " ") + " ":
            return True
    return False


def killswitch_owner() -> str | None:
    """The server whose kill switch table is in place, if any."""
    try:
        return KS_MARK.read_text().strip() or None
    except OSError:
        return None


def status() -> dict:
    """{"kind", "name"}; kind is one of
       on          data has come back through the tunnel
       bypassed    the tunnel is up but traffic goes around it (the daemon is fixing it)
       connecting  the tunnel is up but nothing has come back yet (for VERIFY_FOR s)
       silent      ...and still nothing: the server isn't answering
       blocked     no tunnel, and the kill switch is holding traffic back
       wait        meant to be up, isn't yet (connecting or reconnecting)
       off"""
    state = load_state()
    name, intended = tunnel(), state.get("profile")
    if name:
        if state.get("bypassed") == name:
            return {"kind": "bypassed", "name": name}
        if traffic(name)[2] > 0:
            return {"kind": "on", "name": name}
        since = state.get("up_since", 0)
        return {"kind": "connecting" if time.time() - since < VERIFY_FOR else "silent", "name": name}
    owner = killswitch_owner()
    if owner:
        return {"kind": "blocked", "name": intended or owner}
    if intended:
        return {"kind": "wait", "name": intended}
    return {"kind": "off", "name": None}


def wg_unit(name: str) -> str:
    return f"wg-quick@{name}.service"


def ks_unit(name: str) -> str:
    return f"mars-vpn-killswitch@{name}.service"


def systemctl(verb: str, *units: str) -> str | None:
    """-> None, or why it failed"""
    if not units:
        return None
    r = quiet(["systemctl", "--no-ask-password", verb, *units])
    if r.returncode == 0:
        return None
    err = r.stderr.strip()
    if "authentication required" in err.lower() or "access denied" in err.lower():
        return NO_ACCESS
    return err.splitlines()[-1] if err else f"systemctl {verb} failed"


def raise_killswitch(name: str) -> str | None:
    # reload-or-restart: an active unit re-runs "up" (one atomic table swap); an idle one starts
    return systemctl("reload-or-restart", ks_unit(name))


def lower_killswitches(keep: str | None = None) -> str | None:
    # A unit whose table was since replaced by another's only marks itself stopped.
    r = quiet(["systemctl", "list-units", "--plain", "--no-legend", "--state=active",
               "mars-vpn-killswitch@*.service"])
    units = [line.split()[0] for line in r.stdout.splitlines() if line.strip()]
    return systemctl("stop", *(u for u in units if not keep or u != ks_unit(keep)))


def wg_error(name: str, fallback: str) -> str:
    """wg-quick's own last words beat systemd's "see journalctl"."""
    r = quiet(["journalctl", f"_SYSTEMD_UNIT={wg_unit(name)}", "--since", "-2min", "-n", "8", "-o", "cat",
               "--no-pager"])
    lines = [line for line in r.stdout.splitlines() if line.strip() and not line.startswith("[#]")]
    return lines[-1] if lines else fallback


def connect(name: str, auto: bool = False) -> str | None:
    if not profile(name):
        return f"No server called {name}"
    state = load_state()
    ks, before = state.get("killswitch", False), tunnel()
    # The kill switch goes up first (it lets only the new server through), so switching from
    # one server to another never has a moment in the open.
    if ks and (err := raise_killswitch(name)):
        return err
    if before and before != name:
        systemctl("stop", wg_unit(before))
    save_state(profile=name, last=name, auto_on=auto or None, changed=time.time(),
               up_since=time.time() if before != name else state.get("up_since", time.time()))
    if before != name and (err := systemctl("start", wg_unit(name))):
        err = wg_error(name, err)
        if before and not systemctl("start", wg_unit(before)):
            save_state(profile=before, last=before, changed=time.time(), up_since=time.time())
            if ks:
                raise_killswitch(before)
        else:
            save_state(profile=None, auto_on=None, up_since=None, changed=time.time())
            lower_killswitches()
        return err
    if ks:
        raise_killswitch(name)  # again, now with the live endpoint and wg-quick's fwmark
    lower_killswitches(keep=name if ks else None)
    return None


def connect_to(key: str, auto: bool = False) -> str | None:
    """Connect to a place: the fastest of its servers (or stay, if already on one of them)."""
    names = resolve(key)
    if not names:
        return f"Nothing to connect to in {key_title(key) or key}"
    save_state(location=key)
    if tunnel() in names:
        return None
    return connect(fastest(names), auto)


def disconnect() -> str | None:
    save_state(profile=None, auto_on=None, up_since=None, bypassed=None, changed=time.time())
    err = lower_killswitches()
    current = tunnel()
    if current:  # in the journal of whoever asked (panel: mars-shell, bar: waybar, daemon)
        log(f"mars-vpn: disconnecting {current}")
    return (systemctl("stop", wg_unit(current)) if current else None) or err


def set_killswitch(on: bool) -> str | None:
    state = save_state(killswitch=on or None)
    if not on:
        return lower_killswitches()
    name = state.get("profile")
    return raise_killswitch(name) if name else None  # else armed: it goes up with the next connection


def set_trusted(ssid: str, trusted: bool) -> None:
    current = [s for s in load_state().get("trusted", []) if s != ssid] + ([ssid] if trusted else [])
    save_state(trusted=sorted(current) or None)
