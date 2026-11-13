"""Servers the way people pick them: provider > country > city, and the fastest in a place."""

import json
import random
import re
import threading

from .state import (INDEX, MULLVAD_NAME, NAME, PLACES, STATE, STATE_DIR, load_state, quiet,
                    read_json)

MULLVAD_RELAYS = "https://api.mullvad.net/www/relays/wireguard/"
GET = {"Mullvad": "https://mullvad.net/en/account/wireguard-config",
       "Proton": "https://account.protonvpn.com/downloads"}
PROVIDER_ORDER = ("Mullvad", "Proton", "Self-hosted")
PICK_FROM = 6        # servers pinged to choose the fastest in a place

COUNTRIES = {
    "AE": "United Arab Emirates", "AL": "Albania", "AM": "Armenia", "AR": "Argentina", "AT": "Austria",
    "AU": "Australia", "AZ": "Azerbaijan", "BA": "Bosnia", "BD": "Bangladesh", "BE": "Belgium",
    "BG": "Bulgaria", "BH": "Bahrain", "BR": "Brazil", "BT": "Bhutan", "BY": "Belarus", "CA": "Canada",
    "CH": "Switzerland", "CL": "Chile", "CN": "China", "CO": "Colombia", "CR": "Costa Rica", "CY": "Cyprus",
    "CZ": "Czechia", "DE": "Germany", "DK": "Denmark", "DZ": "Algeria", "EC": "Ecuador", "EE": "Estonia",
    "EG": "Egypt", "ES": "Spain", "FI": "Finland", "FR": "France", "GB": "United Kingdom", "GE": "Georgia",
    "GR": "Greece", "GT": "Guatemala", "HK": "Hong Kong", "HR": "Croatia", "HU": "Hungary",
    "ID": "Indonesia", "IE": "Ireland", "IL": "Israel", "IN": "India", "IS": "Iceland", "IT": "Italy",
    "JO": "Jordan", "JP": "Japan", "KE": "Kenya", "KH": "Cambodia", "KR": "South Korea", "KW": "Kuwait",
    "KZ": "Kazakhstan", "LA": "Laos", "LK": "Sri Lanka", "LT": "Lithuania", "LU": "Luxembourg",
    "LV": "Latvia", "MA": "Morocco", "MD": "Moldova", "MK": "North Macedonia", "MM": "Myanmar",
    "MN": "Mongolia", "MT": "Malta", "MX": "Mexico", "MY": "Malaysia", "NG": "Nigeria", "NL": "Netherlands",
    "NO": "Norway", "NP": "Nepal", "NZ": "New Zealand", "OM": "Oman", "PA": "Panama", "PE": "Peru",
    "PH": "Philippines", "PK": "Pakistan", "PL": "Poland", "PR": "Puerto Rico", "PT": "Portugal",
    "QA": "Qatar", "RO": "Romania", "RS": "Serbia", "RU": "Russia", "SA": "Saudi Arabia", "SE": "Sweden",
    "SG": "Singapore", "SI": "Slovenia", "SK": "Slovakia", "TH": "Thailand", "TN": "Tunisia",
    "TR": "Türkiye", "TW": "Taiwan", "UA": "Ukraine", "US": "United States", "UY": "Uruguay",
    "VE": "Venezuela", "VN": "Vietnam", "ZA": "South Africa",
}

_profiles_cache: tuple = (None, [])


def country_of(name: str) -> str:
    """Proton names start with the country (ch-12, us-ny-24), Mullvad's too (se-sto-wg-001).
    Both number their servers; a name without a digit is someone's own ("my-server")."""
    if not re.search(r"\d", name):
        return ""
    words = [w.upper() for w in re.split(r"[^A-Za-z]+", name) if w]
    if words and words[0] in ("WG", "PROTON", "PVPN", "MULLVAD", "VPN"):
        words = words[1:]
    cc = words[0] if words else ""
    cc = "GB" if cc == "UK" else cc
    return cc if cc in COUNTRIES else ""


def flag(cc: str) -> str:
    return "".join(chr(0x1F1E6 + ord(c) - ord("A")) for c in cc) if len(cc) == 2 else ""


def fetch_places() -> None:
    """Mullvad's public relay list names every server's city ("se-sto-wg-001" -> Stockholm)."""
    r = quiet(["curl", "-fsS", "--max-time", "15", "-A", "mars-vpn", MULLVAD_RELAYS])
    try:
        relays = json.loads(r.stdout)
        places = {x["hostname"]: [x["country_code"].upper(), x["country_name"], x["city_name"]]
                  for x in relays if x.get("hostname")}
    except (ValueError, KeyError, TypeError, AttributeError):
        return
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    tmp = PLACES.with_suffix(".tmp")
    tmp.write_text(json.dumps(places, ensure_ascii=False))
    tmp.replace(PLACES)


def profiles() -> list[dict]:
    """Every server, with its provider, country, city and the title it's shown by. Worked
    out again only when one of the three files it comes from changes (the panel asks
    several times a second, and Mullvad's zip is 500+ servers)."""
    global _profiles_cache
    entries, raw_state, places = read_json(INDEX, []), read_json(STATE, {}), read_json(PLACES, {})
    sources = (entries, raw_state, places)  # held, so `is` can't match a reused address
    if _profiles_cache[0] and all(a is b for a, b in zip(_profiles_cache[0], sources)):
        return list(_profiles_cache[1])
    seen, names = raw_state.get("seen", {}), raw_state.get("names", {})
    own_count = sum(1 for e in entries if not e.get("provider") and not MULLVAD_NAME.fullmatch(e.get("name", "")))
    out = []
    for e in entries:
        if not NAME.fullmatch(e.get("name", "")):
            continue
        p = dict(e)
        name = p["name"]
        provider = p.get("provider") or ("Mullvad" if MULLVAD_NAME.fullmatch(name) else "")
        p["own"] = not provider
        p["provider"] = provider or "Self-hosted"
        if name in places:
            p["cc"], p["country"], p["city"] = places[name]
        else:
            p["cc"] = seen.get(name, {}).get("cc") or ("" if p["own"] else country_of(name))
            p["country"] = COUNTRIES.get(p["cc"], p["cc"])
            p["city"] = seen.get(name, {}).get("city", "")
        if names.get(name):
            p["title"] = names[name]
        elif p["own"]:
            p["title"] = "Home Server" if own_count == 1 else name
        else:
            p["title"] = ", ".join(x for x in (p["city"], p["country"]) if x) or name
        out.append(p)
    _profiles_cache = (sources, out)
    return list(out)


def profile(name: str | None) -> dict | None:
    return next((p for p in profiles() if p["name"] == name), None) if name else None


def locations(ps: list[dict] | None = None) -> list[dict]:
    """Servers grouped: provider > country > city. Self-hosted ones and any without a known
    country are listed one by one.
    -> [{"provider", "countries": [{"key", "cc", "name", "servers", "cities": [{"key", "name",
        "servers"}]}], "servers": [profile]}]"""
    groups: dict[str, dict] = {}
    for p in profiles() if ps is None else ps:
        g = groups.setdefault(p["provider"], {"provider": p["provider"], "countries": {}, "servers": []})
        if p["own"] or not p["cc"]:
            g["servers"].append(p)
            continue
        c = g["countries"].setdefault(p["cc"], {"key": f"{p['provider']}/{p['cc']}", "cc": p["cc"],
                                               "name": p["country"] or p["cc"], "servers": [], "cities": {}})
        c["servers"].append(p["name"])
        if p["city"]:
            c["cities"].setdefault(p["city"], []).append(p["name"])
    out = []
    for g in sorted(groups.values(), key=lambda g: (PROVIDER_ORDER.index(g["provider"])
                                                   if g["provider"] in PROVIDER_ORDER else 1.5, g["provider"])):
        countries = []
        for c in sorted(g["countries"].values(), key=lambda c: c["name"]):
            c["cities"] = [{"key": f"{c['key']}/{city}", "name": city, "servers": servers}
                           for city, servers in sorted(c["cities"].items())]
            countries.append(c)
        out.append({"provider": g["provider"], "countries": countries,
                    "servers": sorted(g["servers"], key=lambda p: p["title"])})
    return out


def resolve(key: str | None) -> list[str]:
    """A place ("Mullvad/SE", "Mullvad/SE/Stockholm", "server/wg0") -> its servers."""
    if not key:
        return []
    parts = key.split("/")
    ps = profiles()
    if parts[0] == "server":
        return [p["name"] for p in ps if len(parts) > 1 and p["name"] == parts[1]]
    if len(parts) < 2:
        return []
    return [p["name"] for p in ps if p["provider"] == parts[0] and p["cc"] == parts[1]
            and (len(parts) < 3 or p["city"] == parts[2])]


def key_title(key: str | None) -> str:
    if not key:
        return ""
    parts = key.split("/")
    if parts[0] == "server":
        p = profile(parts[1]) if len(parts) > 1 else None
        return p["title"] if p else parts[-1]
    ps = [p for p in profiles() if p["provider"] == parts[0] and p["cc"] == parts[1]]
    country = ps[0]["country"] if ps else COUNTRIES.get(parts[1], parts[1])
    return f"{parts[2]}, {country}" if len(parts) > 2 else country


def describe(name: str | None) -> str:
    """"Stockholm, Sweden (Mullvad)", "Home Server": how a server is called in messages."""
    p = profile(name)
    if not p:
        return name or ""
    return p["title"] if p["own"] else f"{p['title']} ({p['provider']})"


def target() -> str | None:
    """Where switching the VPN on goes: the place last picked, else the last server used."""
    state = load_state()
    if resolve(state.get("location")):
        return state["location"]
    ps = profiles()
    last = state.get("last")
    if any(p["name"] == last for p in ps):
        return f"server/{last}"
    full = next((p["name"] for p in ps if p.get("full")), ps[0]["name"] if ps else None)
    return f"server/{full}" if full else None


def endpoint_host(endpoint: str) -> str:
    return endpoint.rsplit(":", 1)[0].strip("[]")


def ping(host: str) -> float | None:
    r = quiet(["ping", "-c", "1", "-W", "1", "-n", "-q", host])
    m = re.search(r"= [\d.]+/([\d.]+)/", r.stdout)
    return float(m[1]) if r.returncode == 0 and m else None


def fastest(names: list[str]) -> str | None:
    """Ping a few of a place's servers at once and take the quickest (any, if none answer)."""
    if len(names) <= 1:
        return names[0] if names else None
    by_name = {p["name"]: p for p in profiles()}
    sample = random.sample(names, min(PICK_FROM, len(names)))
    times: dict[str, float] = {}

    def work(n):
        eps = by_name.get(n, {}).get("endpoints") or []
        if eps and (ms := ping(endpoint_host(eps[0]))) is not None:
            times[n] = ms
    threads = [threading.Thread(target=work, args=(n,), daemon=True) for n in sample]
    for t in threads:
        t.start()
    for t in threads:
        t.join(2)
    return min(times, key=times.get) if times else sample[0]


def place(info: dict) -> str:
    """"Stockholm, Sweden" from an exit lookup."""
    return ", ".join(x for x in (info.get("city"), info.get("country")) if x)
