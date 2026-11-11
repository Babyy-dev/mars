"""mars-session: power menu (CTRL+ALT+DEL).

  mars-session    toggle the menu (bin/mars-session asks mars-shell)

Lock, Sleep, Log out, Restart, Shut down. Nothing happens until one is picked,
so a stray CTRL+ALT+DEL can't end the session any more.
  ←/→ or Tab   move        Enter   pick        1-5   pick directly
  Esc / click outside / CTRL+ALT+DEL again   close

Behind the menu, the screen is frosted: blurred as well as dimmed (shared.frost, a
layer of its own under the menu's). Hyprland fades both in and out; the menu springs up
on its own.
"""

import subprocess

from gi.repository import GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.motion import Presence
from mars_shell.shared.tokens import CAPTION, DISPLAY, SECONDARY_ALPHA
from mars_shell.shared.window import LAYER_FADE_MS, layer_window, on_click_outside


# (label, glyph, command); Lock first so Enter on open is the harmless choice
ACTIONS = [
    ("Lock",      "\U000F033E", ["loginctl", "lock-session"]),
    ("Sleep",     "\U000F0904", ["systemctl", "suspend"]),
    ("Log out",   "\U000F0343", ["uwsm", "stop"]),
    ("Restart",   "\U000F0709", ["systemctl", "reboot"]),
    ("Shut down", "\U000F0425", ["systemctl", "poweroff"]),
]
# a shared .glass.padded over the frost (Panel.frosted) (tiles sit PAD in, so their corners nest)
CSS = f"""
button.action {{ min-width: 64px; }}  /* a shared button.bare */
button.action .tile  {{ min-width: 64px; min-height: 64px; }}  /* a shared .tile: .chosen follows focus */
button.action .glyph {{ font-size: {DISPLAY}px; min-width: 0; }}
button.action .name  {{ font-size: {CAPTION}px; margin: 8px 0 2px; color: alpha(@fg, {SECONDARY_ALPHA}); }}
button.action:focus .name {{ color: @fg; }}
"""


class SessionPanel(Panel):
    name = "session"
    css = CSS
    animate_leave = False  # Hyprland fades it out whole, with its frost
    frosted = True

    def build(self):
        win = self.win = layer_window(self.host, "session")
        root = Gtk.Box()  # clear: the frost is under it (Panel.frosted)
        win.set_child(root)
        on_click_outside(root, self.hide)

        main = Gtk.Box(css_classes=["glass", "padded"], spacing=10)
        self.buttons = []
        for label, glyph, command in ACTIONS:
            button = Gtk.Button(css_classes=["bare", "action"])
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
            tile = Gtk.Box(css_classes=["tile"], halign=Gtk.Align.CENTER)
            tile.append(Gtk.Label(label=glyph, css_classes=["glyph"], hexpand=True))
            box.append(tile)
            box.append(Gtk.Label(label=label, css_classes=["name"]))
            button.set_child(box)
            button.connect("clicked", lambda _b, c=command: self.pick(c))
            button.connect("notify::has-focus",
                           lambda b, _p, t=tile: (t.add_css_class if b.has_focus() else t.remove_css_class)("chosen"))
            hover = Gtk.EventControllerMotion()  # the mouse moves the one highlight, not a second one
            hover.connect("enter", lambda _c, _x, _y, b=button: b.grab_focus())
            button.add_controller(hover)
            main.append(button)
            self.buttons.append(button)

        self.presence = Presence(main, origin=(0.5, 0.5))
        self.presence.set_hexpand(True)
        self.presence.set_vexpand(True)
        self.presence.set_halign(Gtk.Align.CENTER)
        self.presence.set_valign(Gtk.Align.CENTER)
        root.append(self.presence)

    def on_show(self, args):
        self.win.set_focus(self.buttons[0])

    def pick(self, command):
        if not self.shown:  # already on its way out: don't swap the action
            return
        # act only after the overlay has faded away, so hyprlock / the shutdown screen isn't
        # drawn under it
        self.hide(then=lambda: GLib.timeout_add(LAYER_FADE_MS, run, command))

    def on_key(self, name, _state):
        if name.isdigit() and 1 <= int(name) <= len(self.buttons):
            self.buttons[int(name) - 1].activate()
            return True
        step = {"Left": -1, "h": -1, "ISO_Left_Tab": -1, "Right": 1, "l": 1, "Tab": 1}.get(name)
        if step:
            current = next((i for i, b in enumerate(self.buttons) if b.has_focus()), 0)
            self.buttons[(current + step) % len(self.buttons)].grab_focus()
            return True
        return False


def run(command) -> bool:
    subprocess.Popen(command, start_new_session=True,
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return GLib.SOURCE_REMOVE
