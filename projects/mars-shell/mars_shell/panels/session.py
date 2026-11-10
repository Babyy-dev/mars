"""mars-session: power menu (CTRL+ALT+DEL).

  mars-session    toggle the menu (bin/mars-session asks mars-shell)

Lock, Sleep, Log out, Restart, Shut down. Nothing happens until one is picked,
so a stray CTRL+ALT+DEL can't end the session any more.
  ←/→ or Tab   move        Enter   pick        1-5   pick directly
  Esc / click outside / CTRL+ALT+DEL again   close

Behind the menu, the screen is frosted: blurred as well as dimmed. Hyprland fades the
whole layer in and out (windows.lua), the blur with it; the menu springs up on its own.
"""

import subprocess

from gi.repository import GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.motion import Presence
from mars_shell.shared.window import layer_window, on_click_outside


# (label, glyph, command); Lock first so Enter on open is the harmless choice
ACTIONS = [
    ("Lock",      "\U000F033E", ["loginctl", "lock-session"]),
    ("Sleep",     "\U000F0904", ["systemctl", "suspend"]),
    ("Log out",   "\U000F0343", ["uwsm", "stop"]),
    ("Restart",   "\U000F0709", ["systemctl", "reboot"]),
    ("Shut down", "\U000F0425", ["systemctl", "poweroff"]),
]
FADE_OUT_MS = 160  # Hyprland's layersOut: act once the menu has faded away

CSS = """
.scrim {
  background-color: alpha(black, 0.28);
  backdrop-filter: blur(24px);
}
.main { padding: 10px; }  /* a shared .glass: tiles sit 10px in, so their corners nest */

button.action {
  background: transparent; border: none; box-shadow: none; outline: none;
  padding: 0; min-width: 64px;
}
button.action .tile  { min-width: 64px; min-height: 64px; }  /* a shared .tile: .chosen follows focus */
button.action .glyph { font-size: 26px; min-width: 0; }
button.action .name  { font-size: 11px; margin: 8px 0 2px; color: alpha(@fg, 0.6); }
button.action:focus .name { color: @fg; }
"""


class SessionPanel(Panel):
    name = "session"
    css = CSS
    animate_leave = False  # Hyprland fades the frosted layer out whole

    def build(self):
        win = self.win = layer_window(self.host, "session")
        root = Gtk.Box(css_classes=["scrim"])
        win.set_child(root)
        on_click_outside(root, self.hide)

        main = Gtk.Box(css_classes=["glass", "main"], spacing=10)
        self.buttons = []
        for label, glyph, command in ACTIONS:
            button = Gtk.Button(css_classes=["action"])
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
        # act only after the overlay is gone, so hyprlock / the shutdown screen isn't drawn under it
        self.hide(then=lambda: GLib.timeout_add(FADE_OUT_MS, run, command))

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
