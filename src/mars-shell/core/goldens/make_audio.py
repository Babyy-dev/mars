#!/usr/bin/env python3
"""Goldens for the audio module, from today's Python (INTERFACE.md 7.1).

    python3 -I goldens/make_audio.py      (from core/; writes goldens/audio.jsonl)

Made-up PipeWire nodes and devices (their properties, a device's active routes as
audio_endpoints.fields() gives them, a node's state) and what WirePlumber's two APIs
would answer (the default node per class, a node's volume and mute) are handed to the
real code through stand-ins for the Wp objects: shared/audio.py's endpoints(),
default_id(), level(); audio_endpoints.py's naming, icons, availability and numbering;
the Sound panel's Section.draw / Level.show / draw_apps with recording stand-ins for its
widgets; the bar's refresh_sound. What mixer-api computes from the params (which props,
which channel, the cube root) is C: the private-PipeWire test (tests/audio.rs) and the
side-by-side probe (sidebyside/compare_audio.py) pin that part.

Cases: "glyph" (look.volume_glyph and percent), "scenario" (one or more states of the same
panel, one after another).
"""

import json
import random
import sys
import warnings
from pathlib import Path
from types import SimpleNamespace

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from gi.repository import GLib

from mars_shell.shared import audio as audiomod, audio_endpoints as ep
from mars_shell.panels.sound import look, panel as spanel, widgets as sw
from mars_shell.panels.bar import panel as barpanel

R = random.Random(20261115)
OUT = []


class Props:
    def __init__(self, d):
        self.d = d

    def get(self, k):
        return self.d.get(k)

    def new_iterator(self):
        items = [SimpleNamespace(get_key=(lambda k=k: k), get_value=(lambda v=v: v)) for k, v in self.d.items()]
        return SimpleNamespace(foreach=lambda fn: [fn(i) for i in items])


class Node:
    def __init__(self, n):
        self.n = n

    def get_bound_id(self):
        return self.n["id"]

    def get_property(self, name):
        assert name == "properties"
        return Props(self.n["props"])

    def get_state(self):
        return (self.n["state"], None)


class Device:
    def __init__(self, d):
        self.d = d

    def get_bound_id(self):
        return self.d["id"]

    def get_property(self, name):
        assert name == "properties"
        return Props(self.d["props"])


class Interest:
    def __init__(self, gtype):
        self.gtype, self.cls = gtype, None

    def add_constraint(self, _type, key, _verb, value):
        assert key == "media.class"
        self.cls = value.unpack()


FakeWp = SimpleNamespace(
    ObjectInterest=SimpleNamespace(new_type=Interest),
    Node="Node", Device="Device",
    NodeState=SimpleNamespace(RUNNING=3),
    ConstraintType=SimpleNamespace(PW_PROPERTY=1), ConstraintVerb=SimpleNamespace(EQUALS=1),
)
audiomod.Wp = FakeWp
ep.routes = lambda device: device.d["routes"]


class OM:
    def __init__(self, nodes, devices):
        self.nodes, self.devices = nodes, devices

    def new_filtered_iterator_full(self, i):
        if i.gtype == "Node":
            objs = [Node(n) for n in self.nodes if n["props"].get("media.class") == i.cls]
        else:
            objs = [Device(d) for d in self.devices]
        return SimpleNamespace(foreach=lambda fn: [fn(o) for o in objs])


class Emitter:
    def __init__(self, fn):
        self.fn = fn

    def emit(self, *args):
        return self.fn(*args)


def client(st):
    a = audiomod.Audio()
    a.ready, a.connecting = st["ready"], st["connecting"]
    a.om = OM(st["nodes"], st["devices"])
    defaults = st["defaults"]
    a.defaults = Emitter(lambda _sig, cls: defaults.get(cls, audiomod.NONE))
    levels = {n["id"]: n["mixer"] for n in st["nodes"]}

    def mixer(_sig, node_id):
        lv = levels.get(node_id)
        return None if lv is None else GLib.Variant("a{sv}", {"volume": GLib.Variant("d", lv["volume"]),
                                                               "mute": GLib.Variant("b", lv["mute"])})
    a.mixer = Emitter(mixer)
    return a


class W:
    def __init__(self, text=None, *classes, **kw):
        self.text, self.classes, self.visible = text, set(classes), kw.get("visible", True)
        self.tooltip, self.sensitive, self.opacity, self.value = None, True, 1.0, 0.0
        self.children = []

    def set_label(self, t): self.text = t
    def set_visible(self, v): self.visible = bool(v)
    def set_tooltip_text(self, t): self.tooltip = t
    def add_css_class(self, c): self.classes.add(c)
    def remove_css_class(self, c): self.classes.discard(c)
    def set_sensitive(self, v): self.sensitive = bool(v)
    def set_opacity(self, v): self.opacity = v
    def get_value(self): return self.value
    def set_value(self, v): self.value = v
    def set_cursor(self, _c): pass
    def connect(self, *_a): pass
    def append(self, w): self.children.append(w)
    def get_next_sibling(self): return None


class Group:
    def __init__(self, parent=None):
        self.box, self.count, self.rows = W(), 0, []

    def add(self, widget, indent=False):
        self.rows.append(widget)
        self.count += 1

    def clear(self):
        self.rows, self.count = [], 0


class RowW:
    def __init__(self, title, lead=None, check=False, on_click=None):
        self.title, self.lead = title, lead
        self.check = W("")
        self.widget = self


for mod in (sw, spanel):
    mod.box = lambda vertical=False, *classes, **kw: W(None, *classes, **kw)
    mod.label = lambda text="", *classes, **kw: W(text, *classes, **kw)
    mod.Group = Group
    mod.Row = RowW
sw.slider = lambda on_change: W()
sw.Gtk = SimpleNamespace(Button=lambda **kw: W(kw.get("label")), Align=SimpleNamespace(CENTER=0))
sw.Gdk = SimpleNamespace(Cursor=SimpleNamespace(new_from_name=lambda n: None))
sw.app_icon = lambda e: W()


class Sec(sw.Section):
    """A Section whose group keeps its level as the first row and the device rows after."""

    def draw(self, items, default):
        if ([(e.id, e.label, e.icon) for e in items], default) != self.listed:
            self.group.rows = self.group.rows[:1]
        super().draw(items, default)


def section(title, mic):
    s = Sec(W(), title, mic, None, None, None, first=not mic)
    return s


def level_of(lv):
    return {"value": lv.value.text, "glyph": lv.badge.text, "tip": lv.badge.tooltip, "on": "on" in lv.badge.classes,
            "opacity": lv.scale.opacity, "slider": lv.scale.value, "sensitive": lv.widget.sensitive}


def draw_state(st, sections, panel):
    return view_of(client(st), sections, panel)


def view_of(a, sections, panel):
    """What the client, the panel and the bar show (a: an Audio, made-up or real)."""
    out = {}
    for kind in ("sink", "source", "stream"):
        out[kind + "s"] = [{"id": e.id, "name": e.name, "label": e.label, "icon": e.icon, "volume": e.volume,
                            "muted": e.muted, "detail": e.detail, "icon_name": e.icon_name, "app_id": e.app_id,
                            "offered": e.offered} for e in a.endpoints(kind)]
    for kind in ("sink", "source"):
        out["default_" + kind] = a.default_id(kind)
        v, m = a.level(kind)
        out["level_" + kind] = {"volume": v, "muted": m}
    out["missing"] = not a.ready and not a.connecting
    view = {}
    for kind, sec in sections.items():
        sec.draw(a.endpoints(kind), a.default_id(kind))
        view[kind] = {"shown": sec.head.visible, "current": sec.current.id if sec.current else None,
                      "level": level_of(sec.level),
                      "rows": [{"title": r.title, "lead": r.lead, "check": r.check.text} for r in sec.group.rows[1:]]}
    spanel.SoundPanel.draw_apps(panel, a.endpoints("stream"))
    view["apps"] = {"shown": panel.apps_head.visible,
                    "rows": [{"id": i, "title": lv.title.text, "value": lv.value.text, "tooltip": lv.widget.tooltip,
                              "opacity": lv.scale.opacity, "slider": lv.scale.value}
                             for i, lv in panel.apps.items()]}
    out["view"] = view
    got = {}
    bar = SimpleNamespace(sound=SimpleNamespace(set=lambda g, t: got.update(glyph=g, tooltip=t)))
    barpanel.BarPanel.refresh_sound(SimpleNamespace(audio=a, each=lambda only: [bar]))
    out["bar"] = got or None
    return out


PCI_CARD = {"device.api": "alsa", "device.bus": "pci", "device.description": "Built-in Audio",
            "device.icon-name": "audio-card-analog-pci", "media.class": "Audio/Device"}
PORTS = [
    ("[Out] Speaker", "Speaker", "speaker", "Output"), ("[Out] Headphones", "Headphones", "headphones", "Output"),
    ("[Out] HDMI1", "HDMI / DisplayPort 1", "hdmi", "Output"), ("[In] Mic1", "Digital Microphone", "mic", "Input"),
    ("[In] Headset", "Headset Microphone", "headset", "Input"), ("[Out] Line", "Line Out", "line", "Output"),
]


def route(dev_index, port, available=None):
    name, desc, ptype, direction = port
    info = [2, "port.type", ptype, "port.availability-group", "Legacy 1"]
    return {"index": R.randint(0, 9), "direction": direction, "device": dev_index, "name": name,
            "description": desc, "priority": R.choice([100, 200, 9000]),
            "available": R.choice([0, 1, 2]) if available is None else available, "info": info,
            "profiles": [1, 2], "props": None, "devices": [dev_index], "profile": 1, "save": False}


def mixer():
    if R.random() < 0.08:
        return None
    return {"volume": R.choice([0.0, 0.004, 0.005, 0.0051, 0.2, 0.33, 0.333, 0.3334, 0.34, 0.5, 0.66, 0.6667,
                                0.67, 0.8300018168030462, 0.995, 1.0, 1.2, R.random()]),
            "mute": R.random() < 0.25}


def card_nodes(ids, dev_id):
    nodes, routes = [], []
    for kind, cls, pfx in (("sink", "Audio/Sink", "alsa_output"), ("source", "Audio/Source", "alsa_input")):
        for _ in range(R.randint(0, 3)):
            port = R.choice([p for p in PORTS if (p[3] == "Output") == (kind == "sink")])
            dev_index = R.randint(0, 6)
            props = {"media.class": cls, "node.name": f"{pfx}.pci-0000_00_1f.3.HiFi__{port[0][6:]}__{kind}{R.randint(0, 99)}",
                     "node.description": f"Built-in Audio {port[1]}", "node.nick": R.choice([port[1], "HDA Intel", ""]),
                     "device.id": str(dev_id), "card.profile.device": str(dev_index), "device.api": "alsa",
                     "device.bus": "pci", "device.profile.description": R.choice(["", port[1] + " (profile)"])}
            if R.random() < 0.1:
                del props["card.profile.device"]
            if R.random() < 0.1:
                props["card.profile.device"] = "x"
            for k in ("node.nick", "device.profile.description"):
                if not props[k]:
                    del props[k]
            if R.random() < 0.6:
                routes.append(route(dev_index, port))
            nodes.append({"id": next(ids), "props": props, "state": R.choice([1, 2, 3]), "mixer": mixer()})
    return nodes, routes


def bt_nodes(ids, dev_id):
    alias = R.choice(["WH-1000XM4", "Judy's Buds", "JBL Flip 5", "Car Kit", "", "Headset ☆"])
    form = R.choice(["headphone", "headset", "speaker", "portable", "car", "hifi", ""])
    dp = {"device.api": "bluez5", "device.alias": alias, "device.description": alias or "BT Device",
          "device.form-factor": form, "device.icon-name": R.choice(["audio-headphones-bluetooth", "audio-card-bluetooth", ""]),
          "media.class": "Audio/Device"}
    for k in list(dp):
        if not dp[k]:
            del dp[k]
    nodes = []
    for kind, cls in (("sink", "Audio/Sink"), ("source", "Audio/Source")):
        if R.random() < 0.7:
            props = {"media.class": cls, "node.name": f"bluez_{'output' if kind == 'sink' else 'input'}.8C_3E_D3_BF_B8_E6.{R.randint(0, 3)}",
                     "node.description": R.choice([alias, "Bluetooth Output", ""]), "device.id": str(dev_id),
                     "device.api": "bluez5", "device.icon_name": R.choice(["", "audio-headset-bluetooth"])}
            for k in ("node.description", "device.icon_name"):
                if not props[k]:
                    del props[k]
            nodes.append({"id": next(ids), "props": props, "state": R.choice([1, 2, 3]), "mixer": mixer()})
    return {"id": dev_id, "props": dp, "routes": []}, nodes


def usb_nodes(ids, dev_id, product):
    dp = {"device.api": "alsa", "device.bus": "usb", "device.description": product, "media.class": "Audio/Device",
          "device.form-factor": R.choice(["", "headset", "microphone", "webcam"])}
    if not dp["device.form-factor"]:
        del dp["device.form-factor"]
    nodes = []
    for kind, cls in (("sink", "Audio/Sink"), ("source", "Audio/Source")):
        if R.random() < 0.8:
            props = {"media.class": cls, "node.name": f"alsa_{kind}.usb-{product.replace(' ', '_')}-{dev_id}",
                     "node.description": R.choice([product, ""]), "node.nick": R.choice([product + " nick", ""]),
                     "device.id": str(dev_id), "device.bus": "usb"}
            for k in ("node.description", "node.nick"):
                if not props[k]:
                    del props[k]
            nodes.append({"id": next(ids), "props": props, "state": R.choice([1, 2, 3]), "mixer": mixer()})
    return {"id": dev_id, "props": dp, "routes": []}, nodes


def virtual_nodes(ids):
    nodes = []
    for _ in range(R.randint(0, 2)):
        cls = R.choice(["Audio/Sink", "Audio/Source"])
        props = {"media.class": cls, "node.name": R.choice(["easyeffects_sink", "easyeffects_source", "effect_input.eq",
                                                             "null-sink", "v" + str(R.randint(0, 9))]),
                 "node.description": R.choice(["Easy Effects Sink", "Equalizer", "", "Null Output"]),
                 "node.nick": R.choice(["", "nick"])}
        if R.random() < 0.5:
            props["node.link-group"] = "ee_sink_group"
        if R.random() < 0.15:
            props["device.id"] = R.choice(["999", "abc", ""])
        for k in ("node.description", "node.nick"):
            if not props[k]:
                del props[k]
        nodes.append({"id": next(ids), "props": props, "state": R.choice([1, 2, 3]), "mixer": mixer()})
    return nodes


APPS = [
    ("Zen", "zen-bin", "", ""), ("Firefox", "firefox", "firefox", ""), ("Spotify", "spotify", "spotify-client", ""),
    ("mpv", "mpv", "mpv", "io.mpv.Mpv"), ("", "pw-play", "", ""), ("WEBRTC VoiceEngine", "zen-bin", "", ""),
    ("Chromium", "chromium", "chromium-browser", "org.chromium.Chromium"), ("Zen", "zen-bin", "", ""),
]
MEDIA = ["Never Gonna Give You Up", "YouTube", "Playback", "", "Meet – call", "AudioStream", "tab 3"]


def stream_nodes(ids):
    nodes = []
    for _ in range(R.randint(0, 4)):
        name, binary, icon, appid = R.choice(APPS)
        props = {"media.class": "Stream/Output/Audio", "node.name": R.choice([binary, name, "Playback"]),
                 "application.name": name, "application.process.binary": binary,
                 "application.icon-name": icon, "application.id": appid, "media.name": R.choice(MEDIA),
                 "application.process.id": str(R.randint(100, 99999)), "node.description": R.choice(["", name + " desc"])}
        for k in list(props):
            if not props[k] and k != "media.class":
                del props[k]
        if R.random() < 0.1:
            props.pop("node.name", None)
        nodes.append({"id": next(ids), "props": props, "state": R.choice([1, 2, 3, 3, 3, -1, 0]), "mixer": mixer()})
    return nodes


def world():
    ids = iter(R.sample(range(30, 400), 200))
    dev_ids = iter(R.sample(range(10, 29), 15))
    nodes, devices = [], []
    if R.random() < 0.9:
        dev = next(dev_ids)
        n, routes = card_nodes(ids, dev)
        nodes += n
        devices.append({"id": dev, "props": dict(PCI_CARD), "routes": routes})
    for _ in range(R.randint(0, 2)):
        d, n = bt_nodes(ids, next(dev_ids))
        devices.append(d)
        nodes += n
    products = R.sample(["USB Headset", "USB Headset", "Yeti Stereo Microphone", "C920 Webcam"], R.randint(0, 3))
    for p in products:
        d, n = usb_nodes(ids, next(dev_ids), p)
        devices.append(d)
        nodes += n
    nodes += virtual_nodes(ids) + stream_nodes(ids)
    if R.random() < 0.05:
        nodes.append({"id": next(ids), "props": {"media.class": "Audio/Sink", "node.name": "orphan", "device.id": "28",
                                                 "card.profile.device": "1", "node.description": "Orphan"},
                      "state": 2, "mixer": mixer()})
    return nodes, devices


def defaults_for(nodes):
    out = {}
    for cls in ("Audio/Sink", "Audio/Source"):
        mine = [n["id"] for n in nodes if n["props"].get("media.class") == cls]
        roll = R.random()
        if mine and roll < 0.8:
            out[cls] = R.choice(mine)
        elif roll < 0.9:
            out[cls] = R.choice([0, 12345])
    return out


def mutate(nodes, devices):
    nodes = [dict(n, props=dict(n["props"])) for n in nodes]
    for n in nodes:
        if R.random() < 0.3:
            n["mixer"] = mixer()
        if R.random() < 0.15:
            n["state"] = R.choice([1, 2, 3])
    if nodes and R.random() < 0.3:
        nodes.pop(R.randrange(len(nodes)))
    return nodes, devices


def state(nodes, devices, ready=True, connecting=False):
    return {"ready": ready, "connecting": connecting, "nodes": nodes, "devices": devices, "defaults": defaults_for(nodes)}


def panel_stand_ins():
    sections = {"sink": section("Output", False), "source": section("Input", True)}
    panel = SimpleNamespace(apps_head=W(), apps_scroll=W(), apps_group=Group(), apps={}, apps_listed=None,
                            on_app_volume=None)
    return sections, panel


def run(states):
    sections, panel = panel_stand_ins()
    out = []
    for st in states:
        got = draw_state(st, sections, panel)
        out.append({"in": st, "out": got})
    OUT.append({"case": "scenario", "states": out})


def main():
    for v in [0.0, 0.004, 0.005, 0.0051, 0.33, 0.3399, 0.34, 0.5, 0.6699, 0.67, 0.995, 0.9951, 1.0, 1.5,
              0.125, 0.135, 0.145, 0.155, 0.165, 0.175, 0.185, 0.005 + 1e-12] + [R.random() for _ in range(40)]:
        for muted in (False, True):
            OUT.append({"case": "glyph", "volume": v, "muted": muted, "glyph": look.volume_glyph(v, muted),
                        "percent": look.percent(v)})
    run([state([], [], ready=False, connecting=True)])
    run([state([], [], ready=False, connecting=False)])
    run([state([], [])])
    for _ in range(220):
        nodes, devices = world()
        states = [state(nodes, devices)]
        for _ in range(R.randint(0, 3)):
            nodes, devices = mutate(nodes, devices)
            states.append(state(nodes, devices))
        run(states)
    path = HERE / "audio.jsonl"
    with open(path, "w") as f:
        for c in OUT:
            f.write(json.dumps(c, ensure_ascii=False) + "\n")
    print(f"{len(OUT)} cases -> {path}")


if __name__ == "__main__":
    main()
