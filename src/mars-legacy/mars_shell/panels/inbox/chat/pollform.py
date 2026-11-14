"""PollForm: asking a poll, above the message field. A question, then the options: there is
always one empty option more at the end (typing in it brings the next), up to MOST; Enter
goes on to the next field, and from the last filled one sends. "Several answers" lets
people choose more than one. on_send(question, options, selectable) once it's ready: a
question and at least two different options."""

from gi.repository import Gdk, Gtk

from mars_shell.shared.rows import box, label

from ..look import GLYPH_CLOSE, KIND_GLYPHS

MOST = 12  # options, as WhatsApp allows


class PollForm(Gtk.Box):
    def __init__(self, on_send, on_close):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["attached", "polling"], visible=False)
        self.on_send, self.on_close = on_send, on_close
        head = box(False)
        head.append(label(KIND_GLYPHS["poll"], "glyph", "kind"))
        head.append(label("Poll", "title", xalign=0, hexpand=True))
        close = Gtk.Button(label=GLYPH_CLOSE, css_classes=["icon"], tooltip_text="Don't ask it (Escape)",
                           focusable=False)
        close.connect("clicked", lambda _b: self.on_close())
        head.append(close)
        self.append(head)
        self.question = Gtk.Entry(placeholder_text="Ask a question", css_classes=["field", "question"])
        self.question.connect("activate", lambda _e: self.options[0].grab_focus())
        self.question.connect("changed", lambda _e: self.check())
        self.append(self.question)
        self.list = box(True, "options")
        self.append(self.list)
        self.options: list[Gtk.Entry] = []
        foot = box(False, "foot")
        self.several = Gtk.Switch(valign=Gtk.Align.CENTER)
        foot.append(self.several)
        foot.append(label("Several answers", "sub", xalign=0, hexpand=True))
        self.send_button = Gtk.Button(label="Send poll", css_classes=["primary"], sensitive=False)
        self.send_button.connect("clicked", lambda _b: self.send())
        foot.append(self.send_button)
        self.append(foot)
        self.reset()

    def reset(self) -> None:
        self.question.set_text("")
        self.several.set_active(False)
        for entry in self.options:
            self.list.remove(entry)
        self.options = []
        self.add_option()
        self.add_option()
        self.check()

    def open(self) -> None:
        self.reset()
        self.set_visible(True)
        self.question.grab_focus()

    def add_option(self) -> None:
        entry = Gtk.Entry(placeholder_text=f"Option {len(self.options) + 1}", css_classes=["field", "option"])
        entry.connect("changed", self.on_changed)
        entry.connect("activate", self.on_activate)
        # (before the field's own Backspace, which would take the key)
        keys = Gtk.EventControllerKey(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", self.on_key, entry)
        entry.add_controller(keys)
        self.list.append(entry)
        self.options.append(entry)

    def on_changed(self, entry: Gtk.Entry) -> None:
        # one empty option always waits at the end
        if entry is self.options[-1] and entry.get_text() and len(self.options) < MOST:
            self.add_option()
        self.check()

    def on_activate(self, entry: Gtk.Entry) -> None:
        i = self.options.index(entry)
        if self.ready() and (i + 1 >= len(self.options) or not self.options[i + 1].get_text()):
            self.send()
        elif i + 1 < len(self.options):
            self.options[i + 1].grab_focus()

    def on_key(self, _ctrl, keyval, _code, _state, entry: Gtk.Entry) -> bool:
        """Backspace in an empty option (not one of the first two) takes it away."""
        if keyval != Gdk.KEY_BackSpace or entry.get_text() or len(self.options) <= 2:
            return False
        i = self.options.index(entry)
        if entry is self.options[-1]:
            return False
        self.options.remove(entry)
        self.list.remove(entry)
        for n, other in enumerate(self.options):
            other.set_placeholder_text(f"Option {n + 1}")
        self.options[max(0, i - 1)].grab_focus()
        self.options[max(0, i - 1)].set_position(-1)
        self.check()
        return True

    def chosen(self) -> list[str]:
        out = []
        for entry in self.options:
            text = " ".join(entry.get_text().split())
            if text and text not in out:
                out.append(text)
        return out

    def ready(self) -> bool:
        return bool(self.question.get_text().strip()) and len(self.chosen()) >= 2

    def check(self) -> None:
        self.send_button.set_sensitive(self.ready())

    def send(self) -> None:
        if not self.ready():
            return
        question, options = " ".join(self.question.get_text().split()), self.chosen()
        self.on_send(question, options, 0 if self.several.get_active() else 1)
        self.set_visible(False)
