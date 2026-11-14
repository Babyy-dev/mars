"""ReadOnlyFooter: what's under a chat you can't write in (a channel of someone else's), in
the composer's place (Thread.set_footer): Mute or Unmute, and what a bot's button answered
(the composer that would say it isn't there)."""

from gi.repository import Gtk

from mars_shell.shared.rows import box, label

from .look import GLYPH_MUTED


class ReadOnlyFooter(Gtk.Box):
    def __init__(self, service, chat: dict):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, spacing=6, css_classes=["readonly-footer"])
        self.service, self.chat = service, chat
        self.said = label("", "sub", xalign=0.5, visible=False)
        self.append(self.said)
        row = box(False, spacing=8, halign=Gtk.Align.CENTER)
        self.mute = Gtk.Button(css_classes=["plain", "filled"])
        self.mute.connect("clicked", lambda _b: self.toggle())
        row.append(self.mute)
        self.append(row)
        self.show_muted(bool(chat.get("muted")))

    def show_muted(self, muted: bool) -> None:
        self.muted = muted
        inside = box(False, spacing=6)
        if not muted:
            inside.append(label(GLYPH_MUTED, "glyph"))
        inside.append(label("Unmute" if muted else "Mute"))
        self.mute.set_child(inside)

    def toggle(self) -> None:
        muted = not self.muted
        self.show_muted(muted)  # (at once; the daemon's ChatChanged follows)
        self.service.mute_chat(self.chat["id"], -1 if muted else 0,
                               failed=lambda why: (self.show_muted(not muted), self.say(f"Couldn't: {why}")))

    def say(self, text: str) -> None:
        self.said.set_label(text)
        self.said.set_visible(bool(text))
