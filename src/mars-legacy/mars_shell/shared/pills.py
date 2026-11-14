"""PillRow: a few choices of what a list shows, side by side as pills (theme.py's button.pill),
the chosen one filled; scrolls sideways when they don't fit. Each may say how many wait in it.

    row = PillRow(on_pick=lambda key: ...)
    row.set_choices([(0, "All", 0), (12, "Work", 3)])

The first is chosen to begin with; choices given again keep the chosen one where it still is."""

from gi.repository import Gtk

from .rows import box, label


class PillRow(Gtk.ScrolledWindow):
    def __init__(self, on_pick, css: str = ""):
        super().__init__(hscrollbar_policy=Gtk.PolicyType.AUTOMATIC, vscrollbar_policy=Gtk.PolicyType.NEVER,
                         css_classes=["pill-row", *([css] if css else [])])
        self.on_pick = on_pick
        self.row = box(False, spacing=6)
        self.set_child(self.row)
        self.chosen = None
        self.buttons: dict = {}

    def set_choices(self, choices: list) -> None:
        """[(key, name, count)]: count 0 says nothing."""
        while child := self.row.get_first_child():
            self.row.remove(child)
        self.buttons = {}
        for key, name, count in choices:
            button = Gtk.Button(css_classes=["pill"])
            inside = box(False, spacing=6)
            inside.append(label(name))
            if count:
                inside.append(label(str(count) if count < 1000 else "999+", "count", "num"))
            button.set_child(inside)
            button.connect("clicked", lambda _b, k=key: self.pick(k))
            self.buttons[key] = button
            self.row.append(button)
        if self.chosen not in self.buttons:
            self.chosen = choices[0][0] if choices else None
        self.mark()

    def pick(self, key) -> None:
        """Chosen by a click: marked, and said (on_pick)."""
        self.choose(key)
        self.on_pick(key)

    def choose(self, key) -> None:
        """Marked as the chosen one, without saying so."""
        self.chosen = key
        self.mark()

    def mark(self) -> None:
        for key, button in self.buttons.items():
            (button.add_css_class if key == self.chosen else button.remove_css_class)("active")
