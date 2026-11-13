"""The network around the tunnel: which Wi-Fi we're on, and where the internet sees us."""

import json
import re
import time

from .places import COUNTRIES
from .state import PLACES, load_state, quiet, read_json, save_state
from .tunnel import tunnel

EXIT_URLS = ("https://am.i.mullvad.net/json", "https://ipinfo.io/json")
EXIT_FRESH = 600     # s an exit IP lookup stays good


def current_wifi() -> str | None:
    """The SSID iwd is connected to, or None (not on Wi-Fi, or no iwd)."""
    r = quiet(["busctl", "--system", "--json=short", "call", "net.connman.iwd", "/",
               "org.freedesktop.DBus.ObjectManager", "GetManagedObjects"])
    try:
        objects = json.loads(r.stdout)["data"][0]
    except (ValueError, KeyError, IndexError, TypeError):
        return None

    def prop(iface: dict, key: str):
        v = iface.get(key)
        return v.get("data") if isinstance(v, dict) else v

    for ifaces in objects.values():
        station = ifaces.get("net.connman.iwd.Station", {})
        if prop(station, "State") == "connected":
            network = objects.get(prop(station, "ConnectedNetwork") or "", {}).get("net.connman.iwd.Network", {})
            return prop(network, "Name")
    return None


def exit_info() -> dict | None:
    """Where the internet thinks we are: {"ip", "city", "country", "cc", "org"}."""
    for url in EXIT_URLS:
        r = quiet(["curl", "-fsS", "--max-time", "6", "-A", "mars-vpn", url])
        try:
            d = json.loads(r.stdout) if r.returncode == 0 else None
        except ValueError:
            d = None
        if not isinstance(d, dict) or not d.get("ip"):
            continue
        country = d.get("country") or ""
        cc = country.upper() if len(country) == 2 else next((c for c, n in COUNTRIES.items() if n == country), "")
        if len(country) == 2:
            country = COUNTRIES.get(cc, cc)
        org = re.sub(r"^AS\d+\s+", "", d.get("organization") or d.get("org") or "")
        return {"ip": d["ip"], "city": d.get("city") or "", "country": country, "cc": cc, "org": org}
    return None


def remember_exit(name: str | None) -> dict | None:
    """Look up the exit and keep it in the state (with the server's city, when Mullvad's list
    doesn't know it)."""
    info = exit_info()
    if info is None or tunnel() != name:
        return None  # offline, or it changed again while we asked
    changes = {"exit": {**info, "for": name, "at": time.time()}}
    if name and not read_json(PLACES, {}).get(name):
        seen = load_state().get("seen", {})
        seen[name] = {"city": info["city"], "cc": info["cc"] or seen.get(name, {}).get("cc", "")}
        changes["seen"] = seen
    save_state(**changes)
    return info
