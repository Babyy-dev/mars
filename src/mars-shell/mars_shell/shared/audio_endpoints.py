"""What WirePlumber's nodes are, to a person: an output, an input or an app playing, with
a name worth reading, a kind of icon, and whether it's there to pick. No GTK; audio.py
hands these the client's objects.

Names: a Bluetooth device by its alias; a built-in card by the port its node plays
through ("Speaker", "Headphones", "Digital Microphone"), not "Core Ultra 200V Series
Processors HD Audio Speaker"; anything else by its description (a USB headset's
product name), its nick, or its node name, in that order.

Availability: a card's node whose port says nothing is plugged in (an HDMI output with
no monitor that takes sound, an empty headphone jack) isn't offered. The
device's active routes say it: a node of a card's profile device with no active route,
or with one that's unavailable, isn't there.
"""

from dataclasses import dataclass

SINK, SOURCE, STREAM = "Audio/Sink", "Audio/Source", "Stream/Output/Audio"
CLASS_OF = {"sink": SINK, "source": SOURCE, "stream": STREAM}
UNAVAILABLE = 1  # SPA_PARAM_AVAILABILITY_no (0 unknown, 2 yes)


@dataclass
class Endpoint:
    id: int
    kind: str            # sink | source | stream
    name: str            # node.name: what a default is set by
    label: str           # what to call it
    icon: str            # speaker | headphones | headset | hdmi | mic | bluetooth | usb | app
    volume: float = 0.0  # the cubic scale, as wpctl and the OSD show it
    muted: bool = False
    detail: str = ""     # a stream's media.name (the song, the tab)
    icon_name: str = ""  # a stream's app, for the icon theme: icon name or binary
    app_id: str = ""     # a stream's application.id / binary, to find its .desktop file
    offered: bool = True  # there to pick (plugged in, not part of an effects chain)


def props(obj) -> dict:
    """A Wp proxy's properties as a dict of strings."""
    out = {}
    p = obj.get_property("properties") if obj is not None else None
    if p is None:
        return out
    it = p.new_iterator()

    def each(item):
        out[item.get_key()] = item.get_value()
    it.foreach(each)
    return out


# ── SPA pods (a device's routes) ──

def scalar(pod):
    """An int, id, bool, string or double pod's value; None for anything else."""
    for kind in ("int", "id", "boolean", "string", "double", "long", "float"):
        if getattr(pod, f"is_{kind}")():
            ok, value = getattr(pod, f"get_{kind}")()
            return value if ok else None
    return None


def fields(pod) -> dict:
    """An object pod's scalar fields, and its struct fields as lists of scalars
    ("info": key, value, key, value... after a count)."""
    out = {}
    if pod is None or not pod.is_object():
        return out

    def each(item):
        ok, key, value = item.get_property()
        if not ok or value is None:
            return
        if value.is_struct():
            seq = []
            value.new_iterator().foreach(lambda v: seq.append(scalar(v)))
            out[key] = seq
        else:
            out[key] = scalar(value)
    pod.new_iterator().foreach(each)
    return out


def routes(device) -> list[dict]:
    """A device's active routes (cached by WirePlumber: it follows their changes)."""
    out = []
    try:
        it = device.enum_params_sync("Route", None)
    except Exception:  # noqa: BLE001 (a device without routes, or not ready)
        return out
    if it is not None:
        it.foreach(lambda pod: out.append(fields(pod)))
    return out


def info_of(route: dict) -> dict:
    """A route's "info" struct (count, then key/value pairs) as a dict."""
    info = route.get("info") or []
    pairs = info[1:]
    return {pairs[i]: pairs[i + 1] for i in range(0, len(pairs) - 1, 2) if isinstance(pairs[i], str)}


# ── naming ──

def route_for(p: dict, dev_routes: list[dict]) -> dict | None:
    index = p.get("card.profile.device")
    if index is None:
        return None
    try:
        index = int(index)
    except ValueError:
        return None
    return next((r for r in dev_routes if r.get("device") == index), None)


def available(p: dict, dev_routes: list[dict] | None) -> bool:
    if p.get("card.profile.device") is None or not dev_routes:
        return True  # nothing says otherwise (Bluetooth, USB without ports, virtual)
    route = route_for(p, dev_routes)
    return route is not None and route.get("available") != UNAVAILABLE


def icon_of(kind: str, p: dict, dp: dict, route: dict | None) -> str:
    if kind == "stream":
        return "app"
    port = info_of(route).get("port.type", "") if route else ""
    hint = " ".join((port, p.get("device.icon_name", ""), dp.get("device.icon-name", ""),
                     dp.get("device.form-factor", ""))).lower()
    if "headset" in hint or "handsfree" in hint:
        return "headset"
    if "headphone" in hint:
        return "headphones"
    if "hdmi" in hint or "video-display" in hint or "displayport" in hint:
        return "hdmi"
    if dp.get("device.api") == "bluez5" or p.get("device.api") == "bluez5":
        # a Bluetooth speaker says so (its form factor, from the class it announces)
        if any(w in hint for w in ("speaker", "hifi", "portable", "car")):
            return "speaker"
        return "bluetooth"
    if kind == "source":
        return "mic"
    if dp.get("device.bus") == "usb":
        return "usb"
    return "speaker"


def out_loud(icon: str) -> bool:
    """Whether an output with this icon_of() plays into the room, where a microphone hears
    it: anything but headphones and headsets, including a Bluetooth device that doesn't
    say what it is. mars-dictate lowers other sound for it (its lower.py loads this file
    on its own, so this file stays free of imports beyond the standard library)."""
    return icon not in ("headphones", "headset")


def label_of(kind: str, p: dict, dp: dict, route: dict | None) -> str:
    if kind == "stream":
        return p.get("application.name") or p.get("node.description") or p.get("node.name") or "App"
    if dp.get("device.api") == "bluez5" or p.get("device.api") == "bluez5":
        return dp.get("device.alias") or p.get("node.description") or dp.get("device.description") or "Bluetooth"
    if dp.get("device.bus") == "pci" or p.get("device.bus") == "pci":  # the built-in card
        return ((route or {}).get("description") or p.get("device.profile.description")
                or p.get("node.nick") or p.get("node.description") or p.get("node.name", ""))
    return p.get("node.description") or p.get("node.nick") or p.get("node.name", "")


def endpoint(kind: str, node, device) -> Endpoint:
    p = props(node)
    dp = props(device) if device is not None else {}
    dev_routes = routes(device) if device is not None else None
    route = route_for(p, dev_routes or [])
    e = Endpoint(id=node.get_bound_id(), kind=kind, name=p.get("node.name", ""),
                 label=label_of(kind, p, dp, route), icon=icon_of(kind, p, dp, route))
    if kind == "stream":
        e.detail = p.get("media.name", "")
        e.icon_name = p.get("application.icon-name", "") or p.get("application.process.binary", "")
        e.app_id = p.get("application.id", "") or p.get("application.process.binary", "")
    # the inside of an effects chain (Easy Effects' sink, a filter-chain) stands between
    # the apps and the real output: not a device to offer
    e.offered = available(p, dev_routes) and not p.get("node.link-group")
    return e


def unique(items: list[Endpoint]) -> None:
    """Two outputs called the same get numbered (two identical USB headsets)."""
    seen = {}
    for e in items:
        seen.setdefault(e.label, []).append(e)
    for same in seen.values():
        if len(same) > 1:
            for i, e in enumerate(same, 1):
                e.label = f"{e.label} {i}"
