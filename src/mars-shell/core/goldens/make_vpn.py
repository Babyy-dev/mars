#!/usr/bin/env python3
"""Goldens for the vpn module's read side, from today's Python (INTERFACE.md 7.1).

    python3 -I goldens/make_vpn.py      (from core/; writes goldens/vpn.jsonl)

The real panels/vpn code (state, places, tunnel, bar, and the panel's refresh on a stand-in
`self`) runs against made-up trees in a temp dir: /sys/class/net (interfaces with a uevent
and their counters), /var/lib/mars-vpn/profiles.json, ~/.local/state/mars/vpn.json and
vpn-places.json, /run/mars-vpn/killswitch; time.time() frozen. Every server name, address,
SSID and place here is made up (documentation address ranges). Each case: the files, the
time, and what the Python made of them:

  status      tunnel.status()
  bar         bar.bar_json(), parsed
  cli         `mars-vpn status`'s line
  describe    places.describe() for every name in the index (and one that isn't)
  profiles    places.profiles() (the fields core keeps)
  locations   places.locations()
  target      places.target()
  keys        resolve() and key_title() of a few place keys
  panel       VpnPanel.refresh() at the moment the panel opens (no exit lookup done): the
              hero badge, its line, the switch, location and address, the server row, the
              options' values
"""

import json
import random
import shutil
import sys
import tempfile
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from mars_shell.panels.vpn import bar, panel, places, state, tunnel

TMP = Path(tempfile.mkdtemp(prefix="mars-vpn-goldens-"))
NOW = [1794600000.0]
fake_time = SimpleNamespace(time=lambda: NOW[0], monotonic=lambda: 1000.0)
for m in (tunnel, panel):
    m.time = fake_time


def skip_exit_lookup(work, done):
    return None


panel.in_background = skip_exit_lookup
panel.os = SimpleNamespace(path=SimpleNamespace(exists=lambda p: HELPER_THERE[0]))
HELPER_THERE = [True]

R = random.Random(20261115)


def point(root: Path):
    paths = {"INDEX": root / "var/lib/mars-vpn/profiles.json", "KS_MARK": root / "run/mars-vpn/killswitch",
             "NET": root / "sys/class/net", "STATE": root / "state/mars/vpn.json",
             "PLACES": root / "state/mars/vpn-places.json", "STATE_DIR": root / "state/mars"}
    for mod in (state, tunnel, places, panel, bar):
        for k, v in paths.items():
            if hasattr(mod, k):
                setattr(mod, k, v)
    return paths


MULLVAD = ["se-sto-wg-001", "se-sto-wg-002", "se-got-wg-101", "de-fra-wg-005", "de-ber-wg-002", "us-nyc-wg-301",
           "us-lax-wg-102", "gb-lon-wg-001", "jp-tyo-wg-201", "ch-zrh-wg-003", "nl-ams-wg-010"]
PROTON = ["ch-12", "us-ny-24", "uk-05", "is-de-01", "nl-free-7", "proton-jp-3", "wg-se-9", "xx-77", "fr"]
OWN = ["home", "my-server", "office-vpn", "pi"]
WEIRD = ["toolongname-abcdef", "bad name", "", "a/b", "ünï-1"]
PLACES = {
    "se-sto-wg-001": ["SE", "Sweden", "Stockholm"], "se-sto-wg-002": ["SE", "Sweden", "Stockholm"],
    "se-got-wg-101": ["SE", "Sweden", "Gothenburg"], "de-fra-wg-005": ["DE", "Germany", "Frankfurt"],
    "de-ber-wg-002": ["DE", "Germany", "Berlin"], "us-nyc-wg-301": ["US", "USA", "New York NY"],
    "us-lax-wg-102": ["US", "USA", "Los Angeles CA"], "gb-lon-wg-001": ["GB", "UK", "London"],
    "jp-tyo-wg-201": ["JP", "Japan", "Tokyo"], "nl-ams-wg-010": ["NL", "Netherlands", "Amsterdam"],
}
SSIDS = ["Cafe Guest", "Home 5G", "Library", "Office"]


def entry(name: str, provider) -> dict:
    e = {"name": name, "endpoints": [f"198.51.100.{R.randint(1, 250)}:51820"] if R.random() < 0.9 else
         [f"[2001:db8::{R.randint(1, 99)}]:51820"], "address": ["10.64.0.2/32"], "dns": ["10.64.0.1"],
         "full": R.random() < 0.8}
    if provider is not None:
        e["provider"] = provider
    return e


def random_index() -> list:
    out = []
    for name in R.sample(MULLVAD, R.randint(0, len(MULLVAD))):
        out.append(entry(name, R.choice(["Mullvad", "Mullvad", "", None])))
    for name in R.sample(PROTON, R.randint(0, 4)):
        out.append(entry(name, R.choice(["Proton", "Proton", None, ""])))
    for name in R.sample(OWN, R.randint(0, 2)):
        out.append(entry(name, R.choice([None, "", None, "Custom Co"])))
    if R.random() < 0.15:
        out.append(entry(R.choice(WEIRD), None))
    R.shuffle(out)
    return out


def random_state(index: list) -> dict:
    names = [e["name"] for e in index] or ["gone-1"]
    s = {}

    def pick():
        return R.choice(names + ["vanished-9"]) if R.random() < 0.9 else "vanished-9"

    if R.random() < 0.5:
        s["profile"] = pick()
    if R.random() < 0.7:
        s["last"] = pick()
    if R.random() < 0.5:
        keys = ["Mullvad/SE", "Mullvad/SE/Stockholm", "Mullvad/DE/Berlin", "Proton/CH", "Proton/US",
                f"server/{pick()}", "Mullvad/XX", "Nowhere", "Self-hosted/", "server/"]
        s["location"] = R.choice(keys)
    if R.random() < 0.7:
        s["up_since"] = NOW[0] - R.choice([0.5, 3, 11.9, 12, 12.1, 40, 65, 3600, 3725, 90061, -5])
    if R.random() < 0.6:
        s["changed"] = NOW[0] - R.choice([1, 20, 300])
    if R.random() < 0.15:
        s["bypassed"] = pick()
    if R.random() < 0.4:
        s["killswitch"] = True
    if R.random() < 0.4:
        s["auto"] = R.random() < 0.5
    if R.random() < 0.5:
        s["trusted"] = sorted(R.sample(SSIDS, R.randint(0, 3)))
    if R.random() < 0.3:
        s["names"] = {pick(): R.choice(["Work", "Grandma's", "Box"])}
    if R.random() < 0.3:
        s["seen"] = {pick(): {"city": R.choice(["Zurich", "", "Reykjavik"]), "cc": R.choice(["CH", "IS", "", "ZZ"])}}
    if R.random() < 0.6:
        s["exit"] = {"ip": R.choice(["203.0.113.7", "198.51.100.42", ""]), "city": R.choice(["Stockholm", "", "Berlin"]),
                     "country": R.choice(["Sweden", "Germany", ""]), "cc": "SE", "org": "Example Net",
                     "for": R.choice([s.get("profile"), None, pick()]),
                     "at": NOW[0] - R.choice([5, 599, 601, 4000])}
    return s


def write_case(root: Path, c: dict) -> None:
    shutil.rmtree(root, ignore_errors=True)
    for name, iface in c["net"].items():
        d = root / "sys/class/net" / name
        (d / "statistics").mkdir(parents=True)
        (d / "uevent").write_text(iface["uevent"])
        for k, v in zip(("rx_bytes", "tx_bytes", "rx_packets", "tx_packets"), iface["stats"]):
            (d / "statistics" / k).write_text(f"{v}\n")
    (root / "sys/class/net").mkdir(parents=True, exist_ok=True)
    files = {"index": "var/lib/mars-vpn/profiles.json", "state": "state/mars/vpn.json",
             "places": "state/mars/vpn-places.json", "killswitch": "run/mars-vpn/killswitch"}
    for key, rel in files.items():
        if c.get(key) is None:
            continue
        p = root / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(c[key] if isinstance(c[key], str) else json.dumps(c[key], ensure_ascii=False))


class W:
    """A widget's label, classes, state, as refresh() leaves them."""

    def __init__(self):
        self.label, self.classes, self.state, self.sensitive, self.tooltip = None, set(), None, None, None

    def set_label(self, s):
        self.label = s

    def add_css_class(self, c):
        self.classes.add(c)

    def remove_css_class(self, c):
        self.classes.discard(c)

    def set_tooltip_text(self, t):
        self.tooltip = t

    def set_state(self, v):
        self.state = v

    def set_active(self, v):
        self.state = v

    def set_sensitive(self, v):
        self.sensitive = v


def row():
    return SimpleNamespace(lead=W(), sub=W(), title=W(), value=W())


def panel_view() -> dict:
    p = SimpleNamespace(syncing=False, busy=None, ks_busy=False, error=None, exit=None, exit_for=(), here=None,
                        hero=row(), power=W(), location=row(), address=row(), server=row(), ks=W(), auto=W(),
                        on_demand=row(), manage=row(), pages=SimpleNamespace(current="main"))
    p.ask_exit = lambda name, st: panel.VpnPanel.ask_exit(p, name, st)
    helper_error_until_an_hour_after_show = (state.NO_HELPER, 1000.0 + 3600)
    if not HELPER_THERE[0]:
        p.error = helper_error_until_an_hour_after_show
    panel.VpnPanel.refresh(p)
    return {"badge": p.hero.lead.label, "badge_on": "on" in p.hero.lead.classes, "badge_alert": "alert" in p.hero.lead.classes,
            "line": p.hero.sub.label, "line_error": "error" in p.hero.sub.classes, "line_tip": p.hero.sub.tooltip,
            "power": p.power.state, "power_sensitive": p.power.sensitive,
            "location": p.location.value.label, "ip": p.address.value.label,
            "server": {"title": p.server.title.label, "glyph": p.server.lead.label, "value": p.server.value.label},
            "here": p.here, "killswitch": p.ks.state, "auto": p.auto.state, "on_demand": p.on_demand.value.label,
            "manage": p.manage.value.label}


def iface(rx_packets: int, wg: bool = True) -> dict:
    ev = "DEVTYPE=wireguard\nINTERFACE=x\nIFINDEX=9\n" if wg else "INTERFACE=x\nIFINDEX=3\n"
    return {"uevent": ev, "stats": [rx_packets * 120, rx_packets * 90 + 400, rx_packets, rx_packets + 3]}


def title_or_raises(key: str):
    """key_title(), or None where the Python raises (a key without a "/": IndexError)."""
    try:
        return places.key_title(key)
    except IndexError:
        return None


def run(c: dict) -> dict:
    root = TMP / "root"
    write_case(root, c)
    point(root)
    state._json_cache.clear()
    places._profiles_cache = (None, [])
    NOW[0] = c["now"]
    HELPER_THERE[0] = c["helper"]
    out = {"status": tunnel.status(), "bar": json.loads(bar.bar_json())}
    s = out["status"]
    out["cli"] = s["kind"] + (f": {places.describe(s['name'])}" if s["name"] else "")
    names = [e.get("name") for e in (c["index"] if isinstance(c["index"], list) else []) if isinstance(e, dict)]
    out["describe"] = {str(n): places.describe(n) for n in names + ["vanished-9", None] if isinstance(n, str) or n is None}
    keep = ("name", "provider", "own", "cc", "country", "city", "title")
    out["profiles"] = [{k: p[k] for k in keep} for p in places.profiles()]
    out["locations"] = [{"provider": g["provider"], "countries": g["countries"],
                         "servers": [{k: p[k] for k in keep} for p in g["servers"]]} for g in places.locations()]
    out["target"] = places.target()
    keys = ["Mullvad/SE", "Mullvad/SE/Stockholm", "Mullvad/US/New York NY", "Proton/CH", "Proton/GB", "Self-hosted/",
            "server/home", "server/se-sto-wg-001", "server/", "server", "Nowhere", "Mullvad/ZZ"]
    out["keys"] = {k: [places.resolve(k), title_or_raises(k)] for k in keys}
    out["panel"] = panel_view()
    return out


def random_case() -> dict:
    index = random_index()
    st = random_state(index)
    names = [e["name"] for e in index]
    net = {}
    if R.random() < 0.15:
        net["wlan0"] = iface(R.randint(0, 9999), wg=False)
    if R.random() < 0.55 and names:
        up = st.get("profile") if st.get("profile") in names and R.random() < 0.7 else R.choice(names)
        if up and len(up) <= 15 and "/" not in up and up not in ("", ".", ".."):
            net[up] = iface(R.choice([0, 0, 1, 532]))
    if R.random() < 0.1:
        not_ours = "wgx"
        net[not_ours] = iface(5)
    if R.random() < 0.05:
        net["fake0"] = iface(5, wg=False) if not names else iface(5, wg=False)
    c = {"now": NOW[0] + R.random(), "net": net, "index": index if R.random() < 0.95 else R.choice([None, "{oops"]),
         "state": st if R.random() < 0.95 else R.choice([None, "not json"]),
         "places": {k: v for k, v in PLACES.items() if R.random() < 0.8} if R.random() < 0.85 else None,
         "killswitch": R.choice([None, None, None, "", "se-sto-wg-001\n", (st.get("profile") or "home") + "\n"]),
         "helper": R.random() < 0.9}
    return c


def hand_cases() -> list:
    base_index = [entry("se-sto-wg-001", "Mullvad"), entry("se-got-wg-101", "Mullvad"), entry("de-ber-wg-002", "Mullvad"),
                  entry("ch-12", "Proton"), entry("home", None)]
    t = NOW[0]
    cases = []
    for _kind, kind_state, net, ks in [
        ("off", {}, {}, None),
        ("on", {"profile": "se-sto-wg-001", "up_since": t - 65}, {"se-sto-wg-001": iface(10)}, None),
        ("connecting", {"profile": "se-sto-wg-001", "up_since": t - 5}, {"se-sto-wg-001": iface(0)}, None),
        ("silent", {"profile": "se-sto-wg-001", "up_since": t - 30}, {"se-sto-wg-001": iface(0)}, None),
        ("bypassed", {"profile": "se-sto-wg-001", "bypassed": "se-sto-wg-001"}, {"se-sto-wg-001": iface(10)}, None),
        ("blocked", {"profile": "se-sto-wg-001", "killswitch": True}, {}, "se-sto-wg-001\n"),
        ("blocked, nothing meant", {}, {}, "de-ber-wg-002\n"),
        ("wait", {"profile": "ch-12"}, {}, None),
        ("own server, an hour on", {"profile": "home", "up_since": t - 3725}, {"home": iface(3)}, None),
    ]:
        st = {"location": "Mullvad/SE", "last": "se-sto-wg-001", "auto": True, "trusted": ["Home 5G"], **kind_state,
              "exit": {"ip": "203.0.113.7", "city": "Stockholm", "country": "Sweden", "cc": "SE", "org": "Example Net",
                       "for": kind_state.get("profile") if net else None, "at": t - 30}}
        cases.append({"now": t, "net": net, "index": base_index, "state": st, "places": PLACES, "killswitch": ks,
                      "helper": True})
    cases.append({"now": t, "net": {}, "index": None, "state": None, "places": None, "killswitch": None, "helper": False})
    cases.append({"now": t, "net": {}, "index": [], "state": {}, "places": {}, "killswitch": None, "helper": True})
    return cases


def main():
    cases = hand_cases() + [random_case() for _ in range(400)]
    target = HERE / "vpn.jsonl"
    with open(target, "w") as f:
        for c in cases:
            c["out"] = run(c)
            f.write(json.dumps(c, ensure_ascii=False, separators=(",", ":")) + "\n")
    shutil.rmtree(TMP, ignore_errors=True)
    print(f"{len(cases)} cases -> {target}", file=sys.stderr)


if __name__ == "__main__":
    main()
