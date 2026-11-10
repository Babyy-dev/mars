"""The Sound panel: hangs under the bar's volume icon and grows out of it, like the Wi-Fi
one. Output and Input (a level over the devices to choose from), the apps playing, and
Sound Settings… (pavucontrol) for the rest. widgets.py has the parts; shared/audio.py is the
WirePlumber client it reads and changes things through."""

import shutil
import subprocess

from gi.repository import Gtk

from mars_shell.panel import Panel
from mars_shell.shared.elastic import elastic
from mars_shell.shared.motion import Presence
from mars_shell.shared.rows import Group, Row, box, label
from mars_shell.shared.window import GAP, WAYBAR_HEIGHT, layer_window, on_click_outside

from mars_shell.shared.audio import Audio
from .look import APPS_MAX, CSS, SETTINGS, WIDTH
from .widgets import AppLevel, Section


class SoundPanel(Panel):
    name = "sound"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.audio = Audio.shared()
        self.apps: dict[int, AppLevel] = {}
        self.apps_listed = None

    # ── building ──

    def build(self):
        win = self.win = layer_window(self.host, "sound")
        root = Gtk.Box()
        win.set_child(root)
        on_click_outside(root, self.hide)

        self.main = box(True, "glass", "main", width_request=WIDTH)
        self.presence = Presence(self.main, origin=(1.0, 0.0), lift=-8)
        for name, value in (("hexpand", True), ("halign", Gtk.Align.END), ("valign", Gtk.Align.START),
                            ("margin-top", WAYBAR_HEIGHT + GAP), ("margin-end", GAP)):
            self.presence.set_property(name, value)
        root.append(self.presence)

        self.sections = {
            "sink": Section(self.main, "Output", False, lambda v: self.on_volume("sink", v),
                            lambda: self.on_mute("sink"), lambda e: self.audio.set_default("sink", e.name),
                            first=True),
            "source": Section(self.main, "Input", True, lambda v: self.on_volume("source", v),
                              lambda: self.on_mute("source"), lambda e: self.audio.set_default("source", e.name)),
        }
        self.apps_head = label("Apps", "header")
        self.main.append(self.apps_head)
        self.apps_box = box(True)
        self.apps_group = Group(self.apps_box)
        self.main.append(elastic(Gtk.ScrolledWindow(child=self.apps_box, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                                    propagate_natural_height=True, max_content_height=APPS_MAX)))

        self.missing = label("Sound isn't available: PipeWire or WirePlumber isn't running.", "footer",
                             wrap=True, max_width_chars=40, visible=False)
        self.main.append(self.missing)

        self.more = box(True, margin_top=14)
        self.main.append(self.more)
        Group(self.more).add(Row("Sound Settings…", on_click=self.open_settings).widget)

    # ── open and close ──

    def show(self, args=()):
        """The first open waits for the client to connect (~10 ms), so the panel comes in
        with its devices instead of filling in under its entrance."""
        if self.shown or self.audio.ready:
            super().show(args)
            return
        self.audio.when_ready(lambda: self.show_now(args), lambda: self.show_now(args))

    def show_now(self, args) -> None:
        if not self.shown:
            super().show(args)

    def on_show(self, _args):
        self.audio.watch(self.refresh)
        self.audio.start()  # (if it was lost or never came: try again)
        self.more.set_visible(bool(shutil.which(SETTINGS[0])))
        self.refresh()

    def on_hide(self):
        self.audio.unwatch(self.refresh)
        for section in self.sections.values():
            section.forget()
        self.apps_group.clear()
        self.apps.clear()
        self.apps_listed = None

    # ── drawing ──

    def refresh(self):
        if not self.built or not self.shown:
            return
        audio = self.audio
        self.missing.set_visible(not audio.ready and not audio.connecting)
        for kind, section in self.sections.items():
            section.draw(audio.endpoints(kind), audio.default_id(kind))
        self.draw_apps(audio.endpoints("stream"))

    def draw_apps(self, streams):
        for w in (self.apps_head, self.apps_box):
            w.set_visible(bool(streams))
        labels = [e.label for e in streams]
        titles = [e.detail if labels.count(e.label) > 1 and e.detail else e.label for e in streams]
        key = [(e.id, t, e.icon_name) for e, t in zip(streams, titles)]
        if key != self.apps_listed:
            self.apps_listed = key
            self.apps_group.clear()
            self.apps.clear()
            for e, title in zip(streams, titles):
                self.apps[e.id] = AppLevel(e, title, self.on_app_volume)
                self.apps_group.add(self.apps[e.id].widget, indent=True)
        for e in streams:
            self.apps[e.id].show(e)

    # ── doing ──

    def on_volume(self, kind: str, value: float):
        current = self.sections[kind].current
        if current is not None:  # dragging up from muted unmutes, as the OSD's bar does
            self.audio.set_volume(current.id, volume=value, mute=False if current.muted and value > 0 else None)

    def on_mute(self, kind: str):
        current = self.sections[kind].current
        if current is not None:
            self.audio.set_volume(current.id, mute=not current.muted)

    def on_app_volume(self, node_id: int, value: float):
        self.audio.set_volume(node_id, volume=value)

    def open_settings(self):
        command = ["uwsm-app", "--", *SETTINGS] if shutil.which("uwsm-app") else list(SETTINGS)
        self.hide(then=lambda: subprocess.Popen(command, start_new_session=True, stdout=subprocess.DEVNULL,
                                                stderr=subprocess.DEVNULL))
