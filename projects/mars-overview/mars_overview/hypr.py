"""Hyprland over its socket (no hyprctl process per call), and the overview's model:
which workspaces to show and where each window sits in them."""

import os
import re
import socket
from types import SimpleNamespace

from .config import PERSISTENT, WAYBAR_CONFIG

# json is imported where it's used, only while an overview opens: the waiting app would carry
# it for nothing. (re and socket cost nothing here: PyGObject's GLib loads them anyway.)


def request(cmd: str) -> str:
    path = f"{os.environ['XDG_RUNTIME_DIR']}/hypr/{os.environ['HYPRLAND_INSTANCE_SIGNATURE']}/.socket.sock"
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
        s.connect(path)
        s.sendall(cmd.encode())
        chunks = []
        while chunk := s.recv(65536):
            chunks.append(chunk)
    return b"".join(chunks).decode()


def query(what: str):
    import json
    return json.loads(request(f"j/{what}"))


def dispatch(dispatcher: str) -> bool:
    """dispatcher: Lua, e.g. "hl.dsp.focus({ workspace = '3' })" (Hyprland 0.57+)."""
    return request("dispatch " + dispatcher).strip() == "ok"


# Records are SimpleNamespaces, built by keyword: like dataclasses (fields compare equal), but
# importing dataclasses would cost the app ~1MB for as long as it waits in the background.

class Window(SimpleNamespace):
    """address, stable_id, title, cls; x, y, w, h: logical px, relative to the monitor's
    top-left; floating, fullscreen; age: focusHistoryID, 0 = focused most recently."""


class Workspace(SimpleNamespace):
    """id, label, windows; new: the empty "+" tile, a workspace that doesn't exist yet."""

    def __init__(self, id, label, new=False):
        super().__init__(id=id, label=label, windows=[], new=new)


class Model(SimpleNamespace):
    """monitor: connector, e.g. eDP-1; x, y: the monitor in the layout, logical px (for
    grim -g); width, height: the monitor, logical px (a card is the whole screen); px_width:
    physical px; reserved: left, top, right, bottom, the bar's strip; active: workspace shown
    on the monitor now; workspaces."""

    def workspace(self, ws_id: int) -> Workspace | None:
        return next((ws for ws in self.workspaces if ws.id == ws_id), None)


def waybar_labels() -> tuple[dict[str, str], str | None]:
    """The bar's workspace labels (hyprland/workspaces format-icons), so tiles read the same."""
    import json
    try:
        with open(WAYBAR_CONFIG) as f:
            text = f.read()
        text = re.sub(r'^\s*//.*$', "", text, flags=re.M)        # jsonc comments
        text = re.sub(r",(\s*[}\]])", r"\1", text)               # trailing commas
        icons = json.loads(text).get("hyprland/workspaces", {}).get("format-icons", {})
        return {k: v for k, v in icons.items() if k != "default"}, icons.get("default")
    except (OSError, ValueError, AttributeError):
        return {}, None


def load() -> Model:
    monitors = query("monitors")
    mon = next((m for m in monitors if m.get("focused")), monitors[0])
    scale = mon["scale"]
    mon_w, mon_h = mon["width"] / scale, mon["height"] / scale
    if mon.get("transform", 0) % 2:
        mon_w, mon_h = mon_h, mon_w
    res = tuple(mon.get("reserved", (0, 0, 0, 0)))
    ox, oy = mon["x"], mon["y"]
    active = mon["activeWorkspace"]["id"]

    labels, default = waybar_labels()
    def label(ws_id):
        return labels.get(str(ws_id)) or default or str(ws_id)

    # This monitor's workspaces, plus the bar's persistent ones even while empty (unless they
    # live on another monitor).
    workspaces = [ws for ws in query("workspaces") if ws["id"] > 0]
    ids = {ws["id"] for ws in workspaces if ws["monitor"] == mon["name"]}
    elsewhere = {ws["id"] for ws in workspaces if ws["monitor"] != mon["name"]}
    ids |= (set(PERSISTENT) - elsewhere) | {active}
    spaces = {i: Workspace(i, label(i)) for i in sorted(ids)}

    for c in query("clients"):
        ws = spaces.get(c["workspace"]["id"])
        if not ws or not c.get("mapped", True) or c.get("hidden"):
            continue  # other monitors / special workspaces; background tabs of a group
        ws.windows.append(Window(
            address=c["address"], stable_id=str(c.get("stableId", "")), title=c["title"], cls=c["class"],
            x=c["at"][0] - ox, y=c["at"][1] - oy, w=c["size"][0], h=c["size"][1],
            floating=c["floating"], fullscreen=bool(c.get("fullscreen")), age=c.get("focusHistoryID", 99)))
    for ws in spaces.values():
        # Bottom to top: tiled under floating, older under newer; a fullscreen one covers the rest.
        ws.windows.sort(key=lambda w: (w.fullscreen, w.floating, -w.age))

    new_id = max(spaces) + 1
    out = [*spaces.values(), Workspace(new_id, "+", new=True)]
    return Model(monitor=mon["name"], x=ox, y=oy, width=mon_w, height=mon_h, px_width=mon["width"],
                 reserved=res, active=active, workspaces=out)
