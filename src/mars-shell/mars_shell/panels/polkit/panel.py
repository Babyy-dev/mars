"""The password prompt: when a program asks for privileges (pkexec, a polkit action), a
sheet over a frosted screen, asking for your password.

    [lock]
    Authentication Required
    <what polkit says the program wants>
    <the program's command line>
    [ password            ] (as <user> when it isn't you)
    <what PAM says: a wrong password, a locked account, "touch the sensor">
    [ Cancel ] [ Authenticate ]

Enter authenticates, Esc cancels; a wrong password shakes the sheet and asks again.
Requests that come while one is showing wait their turn.

  mars-shell send polkit preview   the sheet with nothing behind it (to look at it;
                                   it never starts PAM)
"""

import os

from gi.repository import Gtk, Pango

from mars_shell.panel import Panel
from mars_shell.shared.motion import WOBBLE, Nudge, Presence
from mars_shell.shared.tokens import DISPLAY
from mars_shell.shared.window import layer_window

from .agent import Agent

GLYPH_LOCK = "\U000F033E"
SHAKE_KICK = 900   # px/s: a wrong password's head-shake

# a shared .glass over the frost (Panel.frosted)
CSS = f"""
.main  {{ padding: 24px 24px 18px; }}
.badge {{ min-width: 56px; min-height: 56px; margin-bottom: 14px; }}  /* a shared .badge, bigger */
.badge .glyph {{ font-size: {DISPLAY}px; min-width: 0; color: @fg; }}
.message {{ margin-top: 6px; }}
.program {{ margin-top: 6px; }}
entry.field {{ margin-top: 16px; }}
.status {{ margin-top: 8px; min-height: 16px; }}
.buttons {{ margin-top: 16px; }}
.buttons button {{ min-height: 32px; }}  /* a shared button.plain.filled and button.primary */
"""


class PolkitPanel(Panel):
    name = "polkit"
    css = CSS
    animate_leave = False  # Hyprland fades it out whole, with its frost (like the session menu)
    frosted = True

    def __init__(self, host):
        super().__init__(host)
        self.agent = None
        self.current = None  # the Request on screen
        self.waiting = []    # Requests behind it

    def on_preload(self):
        self.agent = Agent(self.begin, self.cancelled_by_polkit)
        self.agent.start()

    # ── the sheet ──

    def build(self):
        win = self.win = layer_window(self.host, "polkit")
        root = Gtk.Box()  # clear: the frost is under it (Panel.frosted)
        win.set_child(root)

        main = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["glass", "main"], width_request=380)
        badge = Gtk.Box(css_classes=["badge"], halign=Gtk.Align.CENTER)
        badge.append(Gtk.Label(label=GLYPH_LOCK, css_classes=["glyph"], hexpand=True))
        main.append(badge)
        main.append(Gtk.Label(label="Authentication Required", css_classes=["headline"]))
        self.message = Gtk.Label(css_classes=["meta", "message"], wrap=True, justify=Gtk.Justification.CENTER,
                                 max_width_chars=40)
        main.append(self.message)
        self.program = Gtk.Label(css_classes=["caption", "mono", "program"], ellipsize=Pango.EllipsizeMode.MIDDLE,
                                 max_width_chars=44, selectable=False)
        main.append(self.program)
        self.entry = Gtk.PasswordEntry(css_classes=["field"], show_peek_icon=True, placeholder_text="Password")
        self.entry.connect("activate", lambda _e: self.submit())
        # nothing to send until something's typed: an empty password is a failed login to
        # PAM, and pam_faillock locks the account after three (a stray Enter would count)
        self.entry.connect("changed", lambda e: self.ok.set_sensitive(e.get_sensitive() and bool(e.get_text())))
        main.append(self.entry)
        self.status = Gtk.Label(css_classes=["caption", "status"], wrap=True, justify=Gtk.Justification.CENTER,
                                max_width_chars=44)
        main.append(self.status)
        buttons = Gtk.Box(css_classes=["buttons"], spacing=10, homogeneous=True)
        cancel = Gtk.Button(label="Cancel", css_classes=["plain", "filled"])
        cancel.connect("clicked", lambda _b: self.dismiss())
        self.ok = Gtk.Button(label="Authenticate", css_classes=["primary"])
        self.ok.connect("clicked", lambda _b: self.submit())
        buttons.append(cancel)
        buttons.append(self.ok)
        main.append(buttons)

        self.shake = Nudge(main, feel=WOBBLE)  # a wrong password shakes it
        self.presence = Presence(self.shake, origin=(0.5, 0.5))
        for prop, value in (("hexpand", True), ("vexpand", True), ("halign", Gtk.Align.CENTER),
                            ("valign", Gtk.Align.CENTER)):
            self.presence.set_property(prop, value)
        root.append(self.presence)

    def fill(self, request):
        self.message.set_label(request.message or "A program needs your permission to continue.")
        self.program.set_label(request.program)
        self.program.set_tooltip_text(request.program)
        self.entry.set_text("")
        self.entry.set_sensitive(False)  # until PAM asks
        self.ok.set_sensitive(False)
        self.status.remove_css_class("error")
        self.status.set_label(f"as {request.user}" if request.user and request.identity is not None
                              and request.identity.get_uid() != os.getuid() else "")

    def on_show(self, _args):
        self.win.set_focus(self.entry)

    def on_key(self, name, _state):
        if name == "Escape":
            self.dismiss()
            return True
        return False

    # ── requests ──

    def begin(self, request):
        request.ui = self
        if self.current is None:
            self.present(request)
        else:
            self.waiting.append(request)

    def present(self, request):
        self.current = request
        self.ensure_built()
        self.fill(request)
        self.show([])
        request.start()

    def next(self):
        self.current = None
        while self.waiting:
            request = self.waiting.pop(0)
            if not request.done:
                self.present(request)
                return

    def cancelled_by_polkit(self, cookie: str):
        for request in [self.current, *self.waiting]:
            if request is not None and request.cookie == cookie:
                request.cancel()

    def submit(self):
        if self.current and self.entry.get_sensitive() and self.entry.get_text():
            self.entry.set_sensitive(False)
            self.ok.set_sensitive(False)
            self.status.remove_css_class("error")
            self.status.set_label("Checking…")
            self.current.respond(self.entry.get_text())

    def dismiss(self):
        if self.current:
            self.current.cancel()
        elif self.shown:  # (the preview)
            self.hide()

    # ── what PAM says (Request's ui callbacks) ──

    def on_prompt(self, text: str, echo: bool):
        prompt = text.strip().rstrip(":")
        self.entry.set_property("placeholder-text", prompt if prompt and prompt.lower() != "password" else "Password")
        self.entry.set_text("")
        self.entry.set_sensitive(True)
        self.ok.set_sensitive(False)  # (until something's typed: the "changed" handler)
        if self.status.get_label() == "Checking…":
            self.status.set_label("")
        self.entry.grab_focus()

    def on_info(self, text: str):
        self.status.remove_css_class("error")
        self.status.set_label(text.strip())

    def on_error(self, text: str):
        self.status.add_css_class("error")
        self.status.set_label(text.strip())

    def on_failed(self):
        self.status.add_css_class("error")
        self.status.set_label("Incorrect password, try again")
        self.shake.shove(SHAKE_KICK)

    def on_finished(self, request):
        if request is not self.current:
            if request in self.waiting:
                self.waiting.remove(request)
            return
        self.entry.set_text("")
        if self.waiting:
            self.next()
        else:
            self.current = None
            self.hide()

    def on_hide(self):
        self.entry.set_text("")  # the password doesn't stay in a hidden widget

    def on_command(self, args):
        if args[:1] == ["preview"] and self.current is None:
            self.ensure_built()
            self.message.set_label("Authentication is needed to run `/usr/bin/true' as the super user")
            self.program.set_label("/usr/bin/true")
            self.entry.set_sensitive(True)
            self.ok.set_sensitive(False)
            self.status.set_label("")
            self.show([])
