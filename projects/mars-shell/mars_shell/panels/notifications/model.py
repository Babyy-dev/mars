"""What a notification is, read from the D-Bus call (org.freedesktop.Notifications 1.2),
and the history it lives in. No GTK: images stay raw bytes/paths until a card shows them."""

import json
import os
import re
import time
from dataclasses import dataclass, field
from pathlib import Path

from gi.repository import Gio, GLib

STATE = Path(os.environ.get("XDG_STATE_HOME", Path.home() / ".local/state")) / "mars/notifications.json"
HISTORY_MAX = 50
# ms a toast stays when the app doesn't say (expire_timeout -1), by urgency
DEFAULT_TIMEOUT = {0: 4000, 1: 6000, 2: 0}  # 0: until dismissed
LOW, NORMAL, CRITICAL = 0, 1, 2

# a one-time code: 4-8 digits (or 3+3 split) near a word that says what it is
CODE_WORDS = re.compile(r"\b(code|otp|passcode|password|verification|verify|2fa|pin|login|sign.?in|token)\b", re.I)
CODE = re.compile(r"(?<![\d.,:/-])(\d{3}[ -]\d{3}|\d{4,8})(?![\d.,:/-])")
# an app that's many apps in one (Ferdium: mars/.local/share/mars/data/ferdium-user.js) says
# which one sent it ahead of the summary: "WhatsApp" VIA "Eve". That name is the app
VIA = "\u2063"  # INVISIBLE SEPARATOR


@dataclass
class Image:
    """A notification's picture: raw pixels (image-data hint) or a file."""
    path: str | None = None
    width: int = 0
    height: int = 0
    rowstride: int = 0
    alpha: bool = False
    data: GLib.Bytes | None = None


@dataclass
class Note:
    id: int
    app: str                  # display name
    app_id: str               # desktop entry (or the app name the caller gave)
    icon: str                 # theme icon name, or "" (see image)
    summary: str
    body: str                 # Pango-ish markup as sent (card.py sanitizes)
    actions: list[tuple[str, str]]   # [(key, label)], "default" excluded
    default: bool             # clicking it invokes "default"
    urgency: int
    timeout: int              # ms; 0: until dismissed
    transient: bool           # not kept in history
    resident: bool            # actions don't close it
    image: Image | None
    code: str | None          # a one-time code in it, offered as "Copy Code"
    at: float = field(default_factory=time.time)


def desktop_app(entry: str) -> Gio.DesktopAppInfo | None:
    for name in (entry, entry.lower()):
        if not name:
            continue
        try:
            info = Gio.DesktopAppInfo.new(name if name.endswith(".desktop") else f"{name}.desktop")
        except TypeError:
            info = None
        if info:
            return info
    return None


def image_from(params: GLib.Variant, hints: dict, app_icon: str) -> Image | None:
    """image-data (raw pixels) > image-path > an app_icon that's really a file."""
    hint_dict = params.get_child_value(6)
    for key in ("image-data", "image_data", "icon_data"):
        v = hint_dict.lookup_value(key, None)
        if v is not None and v.get_type_string() == "(iiibiiay)":
            w, h, stride, alpha = (v.get_child_value(i).unpack() for i in range(4))
            return Image(width=w, height=h, rowstride=stride, alpha=alpha,
                         data=v.get_child_value(6).get_data_as_bytes())
    for path in (hints.get("image-path") or hints.get("image_path"), app_icon):
        if isinstance(path, str) and (path.startswith("/") or path.startswith("file://")):
            path = GLib.filename_from_uri(path)[0] if path.startswith("file://") else path
            if os.path.isfile(path):
                return Image(path=path)
    return None


def one_time_code(summary: str, body: str) -> str | None:
    text = re.sub(r"<[^>]+>", " ", f"{summary} {body}")
    if not CODE_WORDS.search(text):
        return None
    m = CODE.search(text)
    return re.sub(r"[ -]", "", m.group(1)) if m else None


def parse(note_id: int, params: GLib.Variant) -> Note:
    app_name, _replaces, app_icon, summary, body, actions, hints, timeout = params.unpack()
    entry = hints.get("desktop-entry") or ""
    info = desktop_app(entry) or desktop_app(app_name)
    icon = ""
    # image-path may be an icon's name too (the spec allows it; notify-send -i sends it there)
    named = hints.get("image-path") or hints.get("image_path") or ""
    if app_icon and not (app_icon.startswith("/") or app_icon.startswith("file://")):
        icon = app_icon
    elif isinstance(named, str) and named and not (named.startswith("/") or named.startswith("file://")):
        icon = named
    elif info and info.get_icon():
        icon = info.get_icon().to_string() or ""
    pairs = list(zip(actions[::2], actions[1::2]))
    urgency = int(hints.get("urgency", NORMAL))
    if timeout < 0:
        timeout = DEFAULT_TIMEOUT.get(urgency, 6000)
    app = (info.get_display_name() if info else "") or app_name or "Notification"
    app_id = entry or app_name
    via, sep, rest = summary.partition(VIA)
    if sep and via.strip():
        app, app_id, summary = via.strip(), f"{app_id}/{via.strip()}", rest
    return Note(
        id=note_id,
        app=app,
        app_id=app_id,
        icon=icon,
        summary=summary,
        body=body,
        actions=[(k, label) for k, label in pairs if k != "default"],
        default=any(k == "default" for k, _ in pairs),
        urgency=urgency,
        timeout=timeout,
        transient=bool(hints.get("transient")),
        resident=bool(hints.get("resident")),
        image=image_from(params, hints, app_icon),
        code=one_time_code(summary, body),
    )


def ago(t: float) -> str:
    s = max(0, int(time.time() - t))
    if s < 60:
        return "now"
    if s < 3600:
        return f"{s // 60}m ago"
    if s < 86400:
        return f"{s // 3600}h ago"
    return time.strftime("%a %H:%M", time.localtime(t))


def load_dnd() -> bool:
    try:
        return bool(json.loads(STATE.read_text()).get("dnd"))
    except (OSError, ValueError):
        return False


def save_dnd(on: bool) -> None:
    STATE.parent.mkdir(parents=True, exist_ok=True)
    tmp = STATE.with_suffix(".tmp")
    tmp.write_text(json.dumps({"dnd": on}))
    tmp.replace(STATE)
