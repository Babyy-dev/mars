#!/usr/bin/env python3
"""Goldens for the wifi and bluetooth modules, from today's Python (INTERFACE.md 7.1).

    python3 -I goldens/make_net.py      (from core/; writes goldens/wifi.jsonl, bluetooth.jsonl)

iwd's and BlueZ's objects are made up (paths, interfaces, properties as GLib unpacks them)
and handed to the real code through a stand-in object manager: the Wi-Fi panel's `read`,
`draw_main`, `draw_list`, `network_row`, `draw_details`, `draw_saved`, `hotspot_summary`,
the formatters of iwd.py; the Bluetooth panel's `read`, `draw_main`, `draw_lists`,
`device_row`, `draw_details`; the bar's Network and Bluetooth sources and its
refresh_network / refresh_bluetooth. The GTK rows and labels are stand-ins that remember
what they were given. Each scenario's states come one after another (the lists' order
memory carries over), the time frozen.
"""

import importlib
import json
import random
import sys
import tempfile
import warnings
from datetime import datetime, timezone
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")
TMP = Path(tempfile.mkdtemp())

iwdmod = importlib.import_module("mars_shell.panels.wifi.iwd")
wpanel = importlib.import_module("mars_shell.panels.wifi.panel")
wpages = importlib.import_module("mars_shell.panels.wifi.pages")
hotspot_page = importlib.import_module("mars_shell.panels.wifi.hotspot_page")
bpanel = importlib.import_module("mars_shell.panels.bluetooth.panel")
bpages = importlib.import_module("mars_shell.panels.bluetooth.pages")
bluezmod = importlib.import_module("mars_shell.panels.bluetooth.bluez")
sources = importlib.import_module("mars_shell.panels.bar.sources")
barpanel = importlib.import_module("mars_shell.panels.bar.panel")

R = random.Random(20261114)
NOW = 1_794_600_000.0


class FixedDatetime(datetime):
    @classmethod
    def now(cls, tz=None):
        return datetime.fromtimestamp(NOW, tz or timezone.utc)


iwdmod.datetime = FixedDatetime


class W:
    """Any widget: remembers its label, visibility, classes, state; children appended."""

    def __init__(self, text=None, *classes, **kw):
        self.text, self.visible, self.classes = text, kw.get("visible", True), set(classes)
        self.children, self.state, self.active, self.sensitive, self.tooltip = [], None, None, True, None
        self.parent = None

    def set_label(self, t): self.text = t
    def get_label(self): return self.text
    def set_visible(self, v): self.visible = bool(v)
    def get_visible(self): return self.visible
    def add_css_class(self, c): self.classes.add(c)
    def remove_css_class(self, c): self.classes.discard(c)
    def set_state(self, v): self.state = v
    def set_active(self, v): self.active = v
    def set_sensitive(self, v): self.sensitive = v
    def set_spinning(self, v): pass
    def set_tooltip_text(self, t): self.tooltip = t
    def set_selectable(self, v): pass
    def set_text(self, t): self.text = t
    def get_text(self): return self.text or ""
    def set_margin_top(self, v): pass
    def get_parent(self): return self.parent
    def get_prev_sibling(self): return None
    def get_first_child(self): return self.children[0] if self.children else None
    def append(self, w):
        self.children.append(w)
        if isinstance(w, W):
            w.parent = self
    def remove(self, w): self.children.remove(w)


def label(text="", *classes, **kw):
    return W(text, *classes, **kw)


class Row:
    def __init__(self, title="", *, lead=None, lead_cls="", icon=None, sub=None, sub_lead=None, value=None,
                 trail=None, chevron=False, check=False, extra=None, size="", title_cls=(), value_cls=(),
                 on_click=None):
        self.widget = W()
        self.widget.row = self
        self.lead = W(lead) if lead is not None else None
        self.title = W(title)
        self.sub = W(sub) if sub is not None else None
        self.value = W(value) if value is not None else None
        self.extra, self.trail = extra, trail
        self.check = W()

    def view(self):
        return {"title": self.title.text, "lead": self.lead.text if self.lead else None,
                "sub": self.sub.text if self.sub else None, "value": self.value.text if self.value else None,
                "lock": bool(self.extra and "lock" in self.extra.classes), "tooltip": self.widget.tooltip,
                "value_tooltip": self.value.tooltip if self.value else None, "info": self.trail is not None,
                "on": bool(self.lead and "on" in self.lead.classes)}


class Group:
    def __init__(self, parent):
        self.box = W("group")
        self.rows = []
        parent.append(self)

    def add(self, w, indent=False):
        self.rows.append(w)

    def clear(self):
        self.rows.clear()


for mod in (wpanel, wpages, bpanel, bpages):
    for name, val in (("Row", Row), ("Group", Group), ("label", label)):
        if hasattr(mod, name):
            setattr(mod, name, val)
wpages.Pages.relink = staticmethod(lambda g: None)
bpages.Pages.relink = staticmethod(lambda g: None)
wpanel.Spinner = bpanel.Spinner = lambda **kw: W()


def _button(**kw):
    b = W()
    b.tooltip = kw.get("tooltip_text")
    b.connect = lambda *a: None
    return b


bpanel.Gtk = SimpleNamespace(Button=_button, Align=SimpleNamespace(CENTER=0))


def items(container):
    out = []
    for c in container.children:
        if isinstance(c, Group):
            out += [{"row": w.row.view()} for w in c.rows]
        elif isinstance(c, W) and c.text is not None and c.text != "group":
            out.append({"label": c.text})
    return out



class Val:
    def __init__(self, v):
        self.v = v

    def unpack(self):
        return self.v


class Proxy:
    def __init__(self, props):
        self.props = props

    def get_cached_property(self, name):
        return Val(self.props[name]) if name in self.props else None


class Obj:
    def __init__(self, path, ifaces):
        self.path, self.ifaces = path, ifaces

    def get_object_path(self):
        return self.path

    def get_interface(self, iface):
        return Proxy(self.ifaces[iface]) if iface in self.ifaces else None


class Manager:
    def __init__(self, objects, owner=":1.8"):
        self.objects, self.owner = objects, owner

    def get_name_owner(self):
        return self.owner

    def get_objects(self):
        return [Obj(p, i) for p, i in sorted(self.objects.items())]

    def get_interface(self, path, iface):
        i = self.objects.get(path, {})
        return Proxy(i[iface]) if iface in i else None

    def connect(self, *a):
        return 1



IWD = "net.connman.iwd"
NAMES = ["Home", "Second Floor Net", "Upstairs", "Café ☕", "Office-5G", "Guest", "eduroam", "IoT 2.4GHz"]


def wifi_objects():
    dev = "/net/connman/iwd/0/3"
    objs = {"/net/connman/iwd/0": {f"{IWD}.Adapter": {"Powered": R.random() < 0.9}}}
    d = {"Name": "wlan0", "Powered": R.random() < 0.9, "Mode": R.choice(["station", "station", "ap"]),
         "Adapter": "/net/connman/iwd/0"}
    if R.random() < 0.1:
        del d["Mode"]
    objs[dev] = {f"{IWD}.Device": d}
    nets = []
    for name in R.sample(NAMES, R.randrange(0, 7)):
        kind = R.choice(["psk", "psk", "open", "8021x", "wep"])
        path = f"{dev}/{name.encode().hex()}_{kind}"
        known = R.random() < 0.4
        n = {"Name": name, "Type": kind, "Device": dev, "Connected": False}
        if known:
            kpath = f"/net/connman/iwd/{name.encode().hex()}_{kind}"
            n["KnownNetwork"] = kpath
            k = {"Name": name, "Type": kind, "Hidden": R.random() < 0.2, "AutoConnect": R.random() < 0.8}
            if R.random() < 0.85:
                k["LastConnectedTime"] = datetime.fromtimestamp(NOW - R.choice([30, 600, 7200, 90000, 5 * 86400, 70 * 86400]),
                                                               timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
            objs[kpath] = {f"{IWD}.KnownNetwork": k}
        objs[path] = {f"{IWD}.Network": n}
        nets.append(path)
    if R.random() < 0.3:
        objs["/net/connman/iwd/46617261776179_psk"] = {f"{IWD}.KnownNetwork": {"Name": "Faraway", "Type": "psk",
                                                                               "Hidden": True, "AutoConnect": False}}
    if R.random() < 0.2:
        objs["/net/connman/iwd/0/9/abcd_psk"] = {f"{IWD}.Network": {"Name": "Other dev", "Type": "psk",
                                                                    "Device": "/net/connman/iwd/0/9"}}
    state = R.choice(["connected", "connected", "disconnected", "connecting", "roaming", "disconnecting"])
    st = {"State": state, "Scanning": R.random() < 0.3}
    if state != "disconnected" and nets:
        st["ConnectedNetwork"] = R.choice(nets)
        objs[st["ConnectedNetwork"]][f"{IWD}.Network"]["Connected"] = True
    if R.random() < 0.95:
        objs[dev][f"{IWD}.Station"] = st
    signals = {p: R.choice([-45, -58, -60, -61, -67, -70, -74, -80, -81, -90]) + R.choice([0, 0.5, 0.37])
               for p in nets if R.random() < 0.8}
    return objs, signals


def wifi_case(objs, signals, diag, info, hs, clients, stand):
    stand.iwd = SimpleNamespace(manager=Manager(objs) if objs is not None else Manager({}, owner=None))
    for name in ("running", "objects", "get"):
        setattr(stand.iwd, name, getattr(iwdmod.Iwd, name).__get__(stand.iwd))
    stand.signals = signals
    stand.diag = diag
    stand.hs, stand.hs_clients = hs, [{}] * clients
    stand.listed = stand.saved_listed = None
    s = stand.read()
    stand.draw_main(s)
    main = {"glyph": stand.hero.lead.text, "on": "on" in stand.hero.lead.classes, "sub": stand.hero.sub.text,
            "switch": stand.power.state, "switchable": stand.power.sensitive,
            "current": ({"title": stand.current.title.text, "lead": stand.current.lead.text, "sub": stand.current.sub.text}
                        if stand.current_group.box.visible else None),
            "lists": stand.list_head.visible, "more": stand.more.visible, "scanning": stand.spinner.visible,
            "saved": stand.saved_row.value.text, "hotspot": stand.hotspot_row.value.text}
    if stand.list_head.visible:
        main["list_title"] = stand.list_title.text
        main["list"] = items(stand.list)
    out = {"main": main}
    stand.info, stand.info_for = info, s.connected
    details = []
    for path in [s.connected] + [k.path for k in s.known]:
        if not path:
            continue
        stand.detail, stand.detail_from = path, "main"
        stand.pages = SimpleNamespace(current="details", go=lambda *a: None)
        stand.d = {k: Row(k, value="") for k in ("signal", "band", "speed", "security", "time", "ip4", "ip6",
                                                 "router", "dns", "bssid", "kind", "last")}
        stand.d.update({k: Row(k) for k in ("auto", "join", "disconnect", "forget")})
        stand.auto = W()
        gone = []
        stand.go = lambda *a: gone.append(1)
        stand.draw_details(s)
        if gone:
            details.append({"path": path, "gone": True})
            continue
        d = {k: r.value.text for k, r in stand.d.items() if r.value is not None and r.value.text != ""}
        d["joined"] = stand.link_group.box.visible
        d["vis"] = {k: stand.d[k].widget.visible for k in ("ip6", "kind", "last", "join", "disconnect", "forget")}
        d["known"] = stand.known_group.box.visible
        d["auto"] = stand.auto.state if stand.known_group.box.visible else None
        details.append({"path": path, **d})
    out["details"] = details
    stand.draw_saved(s)
    out["saved"] = [w.row.view() for w in stand.saved_group.rows]
    return s, out


def wifi_stand():
    st = SimpleNamespace(built=True, shown=True, portal=None, error=None, errors={}, joining=None, asking=None,
                         order={}, order_for=None, listed=None, saved_listed=None, hs_asked=None)
    for name in ("read", "draw_main", "draw_list", "network_row"):
        setattr(st, name, getattr(wpanel.WifiPanel, name).__get__(st))
    st.relink = lambda g: None
    for name in ("draw_details", "draw_saved"):
        setattr(st, name, getattr(wpages.Pages, name).__get__(st))
    for name in ("hotspot_summary", "hs_running"):
        setattr(st, name, getattr(hotspot_page.HotspotPage, name).__get__(st))
    st.hero = SimpleNamespace(lead=W(), sub=W())
    st.power, st.current_group, st.current = W(), SimpleNamespace(box=W()), SimpleNamespace(title=W(), lead=W(), sub=W(), check=W())
    st.sign_in, st.sign_in_sep = SimpleNamespace(widget=W()), None
    st.list_head, st.scroll, st.more, st.spinner, st.rescan, st.list_title = W(), W(), W(), W(), W(), W()
    st.list, st.ask, st.status = W(), W(), W()
    st.saved_row, st.hotspot_row = SimpleNamespace(value=W()), SimpleNamespace(value=W())
    st.details_page = SimpleNamespace(title=W(), back=SimpleNamespace(label=W()))
    st.d = {k: Row(k, value="") for k in ("signal", "band", "speed", "security", "time", "ip4", "ip6", "router",
                                         "dns", "bssid", "kind", "last")}
    st.d.update({k: Row(k) for k in ("auto", "join", "disconnect", "forget")})
    st.link_group, st.addr_group, st.known_group, st.action_group = (SimpleNamespace(box=W()) for _ in range(4))
    st.addr_header, st.auto = W(), W()
    st.saved_group = Group(W())
    st.go = lambda *a: None
    return st


def bar_wifi(objs, hs):
    (TMP / "state.json").write_text(json.dumps(hs)) if hs is not None else (TMP / "state.json").unlink(missing_ok=True)
    sources.HOTSPOT_STATE = TMP / "state.json"
    n = SimpleNamespace(manager=Manager(objs) if objs is not None else Manager({}, owner=None), levels={}, agent_for=None, bars=0,
                        doorbell=SimpleNamespace(ring=lambda p: None), register_agent=lambda p: None)
    n.first = sources.Network.first.__get__(n)
    sources.Network.update(n)
    bar = SimpleNamespace(network=SimpleNamespace(set=lambda g, t: got.update(glyph=g, tip=t)))
    got = {}
    me = SimpleNamespace(network=n, each=lambda only: [bar])
    barpanel.BarPanel.refresh_network(me)
    return {"kind": n.kind, "name": n.name, "bars": n.bars, "hotspot": n.hotspot, **got}


def wifi_main(out):
    for k in [0, 5, 59, 60, 61, 3599, 3600, 3661, 86399, 86400, 90061, 200000]:
        out.append({"case": "duration", "s": k, "out": iwdmod.duration(k)})
    for u in [None, 0, 1, 9, 10, 4, 145, 866, 9999, 10000, 12009, 24019]:
        out.append({"case": "rate", "units": u, "out": iwdmod.rate(u)})
    for d in [None, -30, -59.9, -60, -60.1, -66.5, -67, -74, -80.99, -81, -81.01, -100]:
        out.append({"case": "bars", "dbm": d, "bars": iwdmod.bars(d), "quality": iwdmod.quality(d) if d is not None else None})
    for m in [2412, 2999, 3000, 5180, 5924, 5925, 5955, 0]:
        out.append({"case": "band", "mhz": m, "out": iwdmod.band(m)})
    for k in ["open", "psk", "8021x", "wep", "hotspot", "weird"]:
        out.append({"case": "security", "kind": k, "out": iwdmod.security(k)})
    for back in [None, "", "bad", 0, 60, 119, 120, 3599, 3600, 86399, 86400, 172800, 59 * 86400, 60 * 86400, 400 * 86400, -50]:
        iso = back if not isinstance(back, int) else datetime.fromtimestamp(NOW - back, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        out.append({"case": "ago", "iso": iso, "now": NOW, "out": iwdmod.ago(iso)})
    for hs, clients in [({"state": "off"}, 0), ({"state": "on"}, 0), ({"state": "on"}, 1), ({"state": "on"}, 3),
                        ({"state": "on", "pending": [{"mac": "x"}, {"mac": "y"}]}, 2), ({"state": "waiting"}, 0),
                        ({"state": "error"}, 0), ({"state": "starting"}, 0), ({}, 0)]:
        stand = SimpleNamespace(hs=hs, hs_clients=[{}] * clients, hs_asked=None)
        stand.hs_running = hotspot_page.HotspotPage.hs_running.__get__(stand)
        out.append({"case": "hotspot", "hs": hs, "clients": clients,
                    "out": hotspot_page.HotspotPage.hotspot_summary(stand)})
    for k in range(60):
        stand = wifi_stand()
        objs, signals = wifi_objects()
        states = []
        for step in range(R.randrange(1, 5)):
            if step:
                signals = {p: v + R.choice([0, -8, 8]) for p, v in signals.items()}
                if R.random() < 0.3:
                    objs, signals = wifi_objects()
            nobody = R.random() < 0.05
            diag = R.choice([None, {}, {"RSSI": R.choice([-50, -70, -85]), "Frequency": R.choice([2437, 5180, 5975]),
                                        "Channel": R.choice([6, 36, 1]), "RxBitrate": R.choice([8660, 12009, 0]),
                                        "TxBitrate": 5850, "Security": "WPA2-Personal", "ConnectedTime": R.choice([30, 4000]),
                                        "ConnectedBss": "aa:bb:cc:dd:ee:ff"}, {"RSSI": -62}])
            info = R.choice([{}, {"ip4": "192.168.1.5", "ip6": None, "router": "192.168.1.1", "dns": "1.1.1.1, 8.8.8.8"},
                             {"ip4": "10.0.0.2", "ip6": "2001:db8::2", "router": None, "dns": None}])
            hs = R.choice([{"state": "off"}, {"state": "on", "pending": []}, {"state": "on", "pending": [{"mac": "x"}]}])
            clients = R.choice([0, 2])
            o = None if nobody else objs
            s, view = wifi_case(o, signals, diag, info, hs, clients, stand)
            hsfile = R.choice([hs, None])
            states.append({"objects": o, "signals": signals, "diag": diag, "info": info, "hs": hs, "clients": clients,
                           "view": view, "hs_file": hsfile, "bar": bar_wifi(o, hsfile)})
        out.append({"case": "scenario", "now": NOW, "states": states})



BLUEZ = "org.bluez"
DEVS = [("Pixel Buds", "audio-headset"), ("WH-1000XM4", "audio-headphones"), ("MX Master", "input-mouse"),
        ("Keychron K2", "input-keyboard"), ("Judy's Phone", "phone"), ("JBL Flip", "audio-card"), (None, None),
        ("Xbox Controller", "input-gaming"), ("Thing", "something-else"), ("", "computer")]


def bt_objects():
    objs = {}
    adapters = ["/org/bluez/hci0"] + (["/org/bluez/hci1"] if R.random() < 0.15 else [])
    for a in adapters:
        p = {"Powered": R.random() < 0.8, "Discovering": R.random() < 0.4}
        if R.random() < 0.8:
            p["PowerState"] = R.choice(["on", "off", "off-blocked", "off-enabling", "on-disabling"]) \
                if R.random() < 0.3 else ("on" if p["Powered"] else "off")
        objs[a] = {f"{BLUEZ}.Adapter1": p}
    for i, (name, icon) in enumerate(R.sample(DEVS, R.randrange(0, 8))):
        addr = ":".join(f"{R.randrange(256):02X}" for _ in range(6))
        path = f"{R.choice(adapters)}/dev_{addr.replace(':', '_')}"
        d = {"Adapter": path.rsplit("/", 1)[0], "Address": addr, "Paired": R.random() < 0.5, "Connected": R.random() < 0.3,
             "Trusted": True, "Blocked": R.random() < 0.1}
        if name is not None:
            d["Name"] = name
        if R.random() < 0.3:
            d["Alias"] = R.choice(["", "My " + (name or "thing")])
        if icon:
            d["Icon"] = icon
        if R.random() < 0.6:
            d["RSSI"] = R.choice([-40, -60, -60, -80])
        if R.random() < 0.15:
            d["Bonded"] = True
        objs[path] = {f"{BLUEZ}.Device1": d}
        if R.random() < 0.4:
            objs[path][f"{BLUEZ}.Battery1"] = {"Percentage": R.choice([0, 12, 13, 37, 38, 62, 63, 87, 88, 100])}
    return objs


def bt_stand():
    st = SimpleNamespace(built=True, shown=True, busy={}, errors={}, error=None, prompt=None, discovery="x",
                         order=[], listed=None, detail=None)
    for name in ("read", "draw_main", "draw_lists", "device_row"):
        setattr(st, name, getattr(bpanel.BluetoothPanel, name).__get__(st))
    st.clear = bpanel.BluetoothPanel.clear
    st.draw_details = bpages.Pages.draw_details.__get__(st)
    st.hero = SimpleNamespace(lead=W(), sub=W())
    st.power, st.empty, st.empty_why, st.scroll, st.spinner, st.status = W(), W(), W(), W(), W(), W()
    st.mine, st.others, st.mine_head, st.ask = W(), W(), W(), W()
    st.unplace_ask = lambda: None
    st.details_page = SimpleNamespace(title=W())
    st.d = {k: Row(k, value="") for k in ("kind", "battery", "address")}
    st.d["connect"] = Row("Connect")
    st.info_group = SimpleNamespace(box=W())
    st.detail_status = W()
    st.go = lambda *a: None
    st.relink = lambda g: None
    st.pages = SimpleNamespace(current="main")
    return st


def bt_case(objs, stand):
    stand.bluez = SimpleNamespace(manager=Manager(objs) if objs is not None else Manager({}, owner=None), failed=False)
    for name in ("loading", "running", "objects", "get"):
        setattr(stand.bluez, name, getattr(bluezmod.Bluez, name).__get__(stand.bluez))
    stand.listed = None
    s = stand.read()
    stand.draw_main(s)
    main = {"glyph": stand.hero.lead.text, "on": "on" in stand.hero.lead.classes, "sub": stand.hero.sub.text,
            "switch": stand.power.state, "switchable": stand.power.sensitive, "empty": stand.empty.visible,
            "why": stand.empty_why.text if stand.empty.visible else None, "lists": stand.scroll.visible,
            "discovering": stand.spinner.visible}
    if stand.scroll.visible:
        main["mine_head"] = stand.mine_head.visible
        main["mine"] = items(stand.mine)
        main["others"] = items(stand.others)
    details = []
    for d in s.devices:
        if not d.paired or s.state != "on":
            continue
        stand.detail = d.path
        stand.draw_details(s)
        details.append({"path": d.path, "kind": stand.d["kind"].value.text, "address": stand.d["address"].value.text,
                        "battery": stand.d["battery"].value.text if stand.d["battery"].widget.visible else None})
    return {"main": main, "details": details}


def bar_bt(objs):
    b = SimpleNamespace(bluez=SimpleNamespace(manager=Manager(objs) if objs is not None else Manager({}, owner=None)))
    for name in ("running", "objects"):
        setattr(b.bluez, name, getattr(bluezmod.Bluez, name).__get__(b.bluez))
    sources.Bluetooth.update(b)
    got = {}
    bar = SimpleNamespace(bluetooth=SimpleNamespace(set=lambda g, t: got.update(glyph=g, tip=t)))
    barpanel.BarPanel.refresh_bluetooth(SimpleNamespace(bluetooth=b, each=lambda only: [bar]))
    return {"kind": b.kind, "devices": b.devices, **got}


def bt_main(out):
    from mars_shell.panels.bluetooth import look
    for p in [0, 1, 12, 13, 37, 38, 62, 63, 87, 88, 99, 100, 120, -20]:
        out.append({"case": "battery", "p": p, "out": look.battery(p)})
    for icon in [None, "audio-headset", "phone", "network-wireless", "x"]:
        out.append({"case": "icon", "icon": icon, "kind": bluezmod.kind(icon), "glyph": look.glyph(icon)})
    stand = bt_stand()
    base = {"/org/bluez/hci0": {f"{BLUEZ}.Adapter1": {"Powered": True, "PowerState": "on", "Discovering": True}}}
    def dev(addr, name, rssi):
        return {f"{BLUEZ}.Device1": {"Adapter": "/org/bluez/hci0", "Address": addr, "Name": name, "RSSI": rssi,
                                     "Paired": False, "Connected": False}}
    seq = [{"/org/bluez/hci0/dev_A": dev("A", "Near", -40), "/org/bluez/hci0/dev_B": dev("B", "Far", -80)},
           {"/org/bluez/hci0/dev_A": dev("A", "Near", -90), "/org/bluez/hci0/dev_B": dev("B", "Far", -30)},
           {"/org/bluez/hci0/dev_A": dev("A", "Near", -90), "/org/bluez/hci0/dev_B": dev("B", "Far", -30),
            "/org/bluez/hci0/dev_C": dev("C", "New", -50)}]
    states = []
    for devs in seq:
        o = dict(base, **devs)
        states.append({"objects": o, "view": bt_case(o, stand), "bar": bar_bt(o)})
    out.append({"case": "scenario", "states": states})
    for k in range(70):
        stand = bt_stand()
        objs = bt_objects()
        states = []
        for step in range(R.randrange(1, 4)):
            if step and R.random() < 0.5:
                objs = bt_objects()
            elif step:
                for p, i in objs.items():
                    if f"{BLUEZ}.Device1" in i and "RSSI" in i[f"{BLUEZ}.Device1"]:
                        i[f"{BLUEZ}.Device1"]["RSSI"] += R.choice([0, -30, 30])
            o = None if R.random() < 0.05 else ({} if R.random() < 0.05 else objs)
            states.append({"objects": json.loads(json.dumps(o)), "view": bt_case(o, stand), "bar": bar_bt(o)})
        out.append({"case": "scenario", "states": states})


def main():
    w, b = [], []
    wifi_main(w)
    bt_main(b)
    (HERE / "wifi.jsonl").write_text("".join(json.dumps(c, ensure_ascii=False) + "\n" for c in w))
    (HERE / "bluetooth.jsonl").write_text("".join(json.dumps(c, ensure_ascii=False) + "\n" for c in b))
    print(f"{len(w)} wifi cases, {len(b)} bluetooth cases")


if __name__ == "__main__":
    main()
