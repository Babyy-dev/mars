"""The Sound panel's parts: a level (mute badge, slider, number), a section (Output or
Input: its level over the devices to pick from) and a playing app's row."""

import gi
from gi.repository import Gdk, Gio, Gtk

from mars_shell.shared.rows import END, Group, Row, box, label

from mars_shell.shared.audio_endpoints import Endpoint
from .look import APP_ICON, DEVICE, GLYPH_CHECK, MIC, MIC_OFF, percent, volume_glyph

try:
    gi.require_version("GioUnix", "2.0")
    from gi.repository import GioUnix
    DesktopAppInfo = GioUnix.DesktopAppInfo
except (ValueError, ImportError):
    DesktopAppInfo = Gio.DesktopAppInfo


def slider(on_change) -> Gtk.Scale:
    """A 0..1 slider; on_change(value) only for the person moving it (drag, scroll), not
    for the panel following a change made elsewhere. Not focusable: the first one would
    take the window's focus as it opens and wear a focus ring (the keys have the OSD)."""
    scale = Gtk.Scale(adjustment=Gtk.Adjustment(lower=0, upper=1, step_increment=0.02, page_increment=0.1),
                      draw_value=False, hexpand=True, valign=Gtk.Align.CENTER, focusable=False)
    scale.connect("change-value", lambda _s, _scroll, value: on_change(min(1.0, max(0.0, value))) and False)
    return scale


def follow(scale: Gtk.Scale, value: float) -> None:
    if abs(scale.get_value() - value) > 1e-3:
        scale.set_value(value)


class Level:
    """The mute badge (accent while sound goes through; a click toggles it), the slider
    and the number."""

    def __init__(self, mic: bool, on_volume, on_mute):
        self.mic = mic
        self.widget = box(False, "row", "tall", "level")
        # a shared button.badge as the row's lead (it has the hover); not focusable, like
        # the slider, so it doesn't take the focus as the panel opens
        self.badge = Gtk.Button(label="", css_classes=["lead", "badge"], valign=Gtk.Align.CENTER,
                                focusable=False)
        self.badge.set_cursor(Gdk.Cursor.new_from_name("pointer"))
        self.badge.connect("clicked", lambda _b: on_mute())
        self.widget.append(self.badge)
        self.scale = slider(on_volume)
        self.widget.append(self.scale)
        self.value = label("", "value", "num", xalign=1, valign=Gtk.Align.CENTER)
        self.widget.append(self.value)

    def show(self, volume: float, muted: bool) -> None:
        follow(self.scale, min(1.0, volume))
        self.value.set_label(percent(volume))
        if self.mic:
            glyph, what = (MIC_OFF, "Unmute") if muted else (MIC, "Mute")
        else:
            glyph, what = volume_glyph(volume, muted), "Unmute" if muted else "Mute"
        self.badge.set_label(glyph)
        self.badge.set_tooltip_text(what)
        (self.badge.remove_css_class if muted else self.badge.add_css_class)("on")
        self.scale.set_opacity(0.5 if muted else 1.0)


class Section:
    """Output or Input: a header, then one group with the level of the default device
    over the devices to choose from (a check on the one in use)."""

    def __init__(self, parent: Gtk.Box, title: str, mic: bool, on_volume, on_mute, on_pick, first: bool = False):
        self.head = label(title, "header", *(["first"] if first else []))
        parent.append(self.head)
        self.group = Group(parent)
        self.level = Level(mic, on_volume, on_mute)
        self.group.add(self.level.widget)
        self.on_pick = on_pick
        self.listed = None
        self.current: Endpoint | None = None

    def draw(self, items: list[Endpoint], default: int | None) -> None:
        self.current = next((e for e in items if e.id == default), None)
        for w in (self.head, self.group.box):
            w.set_visible(bool(items))
        if self.current:
            self.level.show(self.current.volume, self.current.muted)
        self.level.widget.set_sensitive(self.current is not None)
        key = ([(e.id, e.label, e.icon) for e in items], default)
        if key == self.listed:
            return
        self.listed = key
        while (child := self.level.widget.get_next_sibling()) is not None:
            self.group.box.remove(child)
        self.group.count = 1
        for i, e in enumerate(items):
            row = Row(e.label, lead=DEVICE.get(e.icon, DEVICE["speaker"]), check=True,
                      on_click=lambda e=e: self.on_pick(e))
            if e.id == default:
                row.check.set_label(GLYPH_CHECK)
            self.group.add(row.widget, indent=i > 0)  # the first hairline spans: it ends the level

    def forget(self) -> None:
        self.listed = None


class AppLevel:
    """A playing app: its icon, its name and level over its slider."""

    def __init__(self, e: Endpoint, title: str, on_volume):
        self.id = e.id
        self.widget = box(False, "row", "app")
        self.widget.set_tooltip_text(e.detail or None)
        lead = box(False, "lead", valign=Gtk.Align.CENTER)
        lead.append(app_icon(e))
        self.widget.append(lead)
        text = box(True, hexpand=True, valign=Gtk.Align.CENTER)
        line = box(False)
        self.title = label(title, hexpand=True, ellipsize=END)
        line.append(self.title)
        self.value = label("", "value", "num", xalign=1)
        line.append(self.value)
        text.append(line)
        self.scale = slider(lambda v: on_volume(self.id, v))
        text.append(self.scale)
        self.widget.append(text)

    def show(self, e: Endpoint) -> None:
        follow(self.scale, min(1.0, e.volume))
        self.value.set_label("Muted" if e.muted else percent(e.volume))
        self.scale.set_opacity(0.5 if e.muted else 1.0)


# ── an app's icon ──

_icons = {}  # app -> icon name, GIcon, or None (the note glyph)


def app_icon(e: Endpoint) -> Gtk.Widget:
    key = f"{e.icon_name}|{e.app_id}|{e.label}"
    if key not in _icons:
        _icons[key] = find_icon(e)
    icon = _icons[key]
    if isinstance(icon, str):
        return Gtk.Image(icon_name=icon, pixel_size=APP_ICON)
    if icon is not None:
        return Gtk.Image(gicon=icon, pixel_size=APP_ICON)
    return label(DEVICE["app"], "mono", xalign=0.5)


def find_icon(e: Endpoint):
    """The theme's icon by the stream's own name for it, else its app's .desktop file's
    (found by id, then by binary or name: Zen's stream says only "zen-bin")."""
    theme = Gtk.IconTheme.get_for_display(Gdk.Display.get_default())
    names = [n for n in (e.icon_name, e.app_id, e.label.lower()) if n]
    for name in names:
        if theme.has_icon(name):
            return name
    for name in names + [n.removesuffix("-bin") for n in names]:
        try:
            info = DesktopAppInfo.new(f"{name}.desktop")
        except TypeError:
            info = None
        if info and info.get_icon():
            return info.get_icon()
    for name in names:
        for group in DesktopAppInfo.search(name):
            for desktop_id in group[:1]:
                info = DesktopAppInfo.new(desktop_id)
                if info and info.get_icon():
                    return info.get_icon()
    return None
