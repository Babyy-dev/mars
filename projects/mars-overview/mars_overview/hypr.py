"""Hyprland over its socket (no hyprctl process per call), and the overview's model:
which workspaces to show and where each window sits in them."""

import json
import os
import re
import socket
from dataclasses import dataclass, field
from pathlib import Path

from .config import PERSISTENT, WAYBAR_CONFIG


def request(cmd: str) -> str:
    path = Path(os.environ["XDG_RUNTIME_DIR"]) / "hypr" / os.environ["HYPRLAND_INSTANCE_SIGNATURE"] / ".socket.sock"
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
        s.connect(str(path))
        s.sendall(cmd.encode())
        chunks = []
        while chunk := s.recv(65536):
            chunks.append(chunk)
    return b"".join(chunks).decode()


def query(what: str):
    return json.loads(request(f"j/{what}"))


def dispatch(*args) -> bool:
    return request("dispatch " + " ".join(map(str, args))).strip() == "ok"


@dataclass
class Window:
    address: str
    stable_id: str
    title: str
    cls: str
    x: float  # logical px, relative to the workspace's work area (below the bar)
    y: float
    w: float
    h: float
    floating: bool
    fullscreen: bool
    age: int  # focusHistoryID: 0 = focused most recently


@dataclass
class Workspace:
    id: int
    label: str
    windows: list[Window] = field(default_factory=list)
    new: bool = False  # the empty "+" tile: a workspace that doesn't exist yet


@dataclass
class Model:
    monitor: str        # connector, e.g. eDP-1
    work_w: float       # work area (monitor minus the bar), logical px
    work_h: float
    mon_w: float        # whole monitor, logical px (the wallpaper covers this)
    mon_h: float
    reserved: tuple     # left, top, right, bottom
    active: int         # workspace shown on the monitor now
    focused: str | None  # address of the focused window
    workspaces: list[Workspace]

    def workspace(self, ws_id: int) -> Workspace | None:
        return next((ws for ws in self.workspaces if ws.id == ws_id), None)


def waybar_labels() -> tuple[dict[str, str], str | None]:
    """The bar's workspace labels (hyprland/workspaces format-icons), so tiles read the same."""
    try:
        text = WAYBAR_CONFIG.read_text()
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
    work_w, work_h = mon_w - res[0] - res[2], mon_h - res[1] - res[3]
    ox, oy = mon["x"] + res[0], mon["y"] + res[1]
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
            c["address"], str(c.get("stableId", "")), c["title"], c["class"],
            c["at"][0] - ox, c["at"][1] - oy, c["size"][0], c["size"][1],
            c["floating"], bool(c.get("fullscreen")), c.get("focusHistoryID", 99)))
    for ws in spaces.values():
        # Bottom to top: tiled under floating, older under newer; a fullscreen one covers the rest.
        ws.windows.sort(key=lambda w: (w.fullscreen, w.floating, -w.age))

    new_id = max(spaces) + 1
    out = [*spaces.values(), Workspace(new_id, "+", new=True)]
    focused = query("activewindow").get("address")
    return Model(mon["name"], work_w, work_h, mon_w, mon_h, res, active, focused, out)
