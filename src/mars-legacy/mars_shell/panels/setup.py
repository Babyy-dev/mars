"""mars-setup: the sheet over the screen while setup.sh (SUPER+SHIFT+R) runs.

It takes the screen the way the power menu does (a frosted backdrop, a card in the middle),
so nobody keeps working while configs reload and the screens blink. setup.sh drives it,
through mars-shell-send:

  send setup step EPOCH TEXT      running: show it (unless dismissed) and say what's going on
  send setup pause EPOCH TEXT     a password prompt is coming: step aside for it
  send setup done EPOCH           finished: a check, then it goes away by itself
  send setup problems EPOCH       finished with problems (their notifications say which):
                                  a "!", and it stays until Esc / Enter / a click

EPOCH is when the run started (date +%s), so the elapsed time survives the host being
restarted mid-run (setup.sh restarts it when its code changed); a new host just picks up
from the next message.

Esc or a click on the backdrop while it runs hides it, and the run carries on: the result
then comes as a notification instead.
"""

import subprocess
import time

from gi.repository import Gtk

from mars_shell.panel import Panel
from mars_shell.shared.loader import Loader
from mars_shell.shared.motion import Presence
from mars_shell.shared.window import layer_window, on_click_outside

DONE_MS = 1300  # how long the check stays before the sheet goes
CSS = """
.card { min-width: 300px; padding: 26px 30px 22px; }
loader { color: @fg; margin-bottom: 14px; }
loader.done { color: @green; }
loader.failed { color: @yellow; }
"""


class SetupPanel(Panel):
    name = "setup"
    css = CSS
    animate_leave = False  # Hyprland fades it out whole, with its frost
    frosted = True

    def __init__(self, host):
        super().__init__(host)
        self.started = time.time()
        self.dismissed = False  # hidden by hand during this run
        self.state = "idle"     # running | paused | done | problems

    def build(self):
        win = self.win = layer_window(self.host, "setup")
        root = Gtk.Box()  # clear: the frost is under it (Panel.frosted)
        win.set_child(root)
        on_click_outside(root, self.dismiss)

        card = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["glass", "card"])
        self.loader = Loader(halign=Gtk.Align.CENTER)
        card.append(self.loader)
        # (titled from the start: `open setup` from a host that has had no message yet)
        self.title = Gtk.Label(label="Refreshing your setup", css_classes=["headline"])
        card.append(self.title)
        self.text = Gtk.Label(css_classes=["meta"], wrap=True, max_width_chars=40,
                              justify=Gtk.Justification.CENTER, margin_top=4)
        card.append(self.text)
        self.clock = Gtk.Label(css_classes=["caption", "num"], margin_top=12)
        card.append(self.clock)

        # cache=False: the dots keep hopping while the card springs in
        self.presence = Presence(card, origin=(0.5, 0.5), cache=False)
        self.presence.set_hexpand(True)
        self.presence.set_vexpand(True)
        self.presence.set_halign(Gtk.Align.CENTER)
        self.presence.set_valign(Gtk.Align.CENTER)
        root.append(self.presence)

    # ── setup.sh's messages ──

    def on_command(self, args):
        if len(args) < 2:
            return
        verb, started, text = args[0], args[1], " ".join(args[2:])
        try:
            started = float(started)
        except ValueError:
            return
        if abs(started - self.started) > 0.5:  # a new run
            self.started, self.dismissed = started, False
            self.state = "idle"
        self.ensure_built()
        if verb == "step":
            self.running(text)
        elif verb == "pause":
            self.state = "paused"
            self.hide()  # the password prompt gets the screen and the keyboard
        elif verb in ("done", "problems"):
            self.finish(verb == "done")

    def running(self, text: str) -> None:
        if self.state not in ("running", "paused"):
            self.loader.reset()
            self.loader.remove_css_class("done")
            self.title.set_label("Refreshing your setup")
        self.state = "running"
        self.text.set_label(text)
        self.tick()
        if not self.dismissed and not self.shown:
            self.show()

    def finish(self, ok: bool) -> None:
        self.state = "done" if ok else "problems"
        took = self.elapsed()
        if self.dismissed:
            notify("Setup applied" if ok else "Setup applied, with problems",
                   f"Took {took}" if ok else f"Their notifications say what went wrong · {took}")
            return
        self.title.set_label("All set" if ok else "Finished with problems")
        self.text.set_label(f"Took {took}" if ok else "Their notifications say what went wrong")
        self.clock.set_label("" if ok else took)
        if ok:
            self.loader.add_css_class("done")
        if not self.shown:  # a host that came up mid-run: show how it ended
            self.loader.reset()
            self.show()
        self.loader.finish(ok)
        if ok:
            self.once(DONE_MS, self.hide)

    # ── the panel ──

    def on_show(self, _args):
        # shown again (SUPER+SHIFT+R pressed while it runs: setup.sh's `open setup`): it's
        # wanted back, so the end shows here rather than as a notification
        self.dismissed = False
        self.every(1000, self.tick)  # (tick() only counts while it runs: a paused run goes on later)

    def on_key(self, name, _state):
        if name in ("Return", "KP_Enter", "space") and self.state in ("done", "problems"):
            self.hide()
            return True
        if name == "Escape":
            self.dismiss()
            return True
        return False

    def dismiss(self) -> None:
        """Esc / a click outside: while it runs, the run carries on without the sheet."""
        if self.state == "running":
            self.dismissed = True
        self.hide()

    def tick(self) -> None:
        if self.state == "running":
            self.clock.set_label(self.elapsed())

    def elapsed(self) -> str:
        s = max(0, int(time.time() - self.started))
        return f"{s // 60}m {s % 60:02d}s" if s >= 60 else f"{s}s"


def notify(summary: str, body: str) -> None:
    # a separate process: the notification server is this one, so a blocking call would wait on itself
    subprocess.Popen(["notify-send", "-a", "Setup", "-e", summary, body], start_new_session=True,
                     stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
