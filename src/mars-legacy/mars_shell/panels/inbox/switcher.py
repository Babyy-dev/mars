"""Switcher: the chat list's title, and what it shows. A click opens the shared menu under it:

    For you         2     what waits for you, from every account (apps.for_you)
    All                   every chat of every account
    ─────
    󰖣 WhatsApp       1     one account; two of the same app are two lines,
     Telegram       3     told apart by the account's name ("WhatsApp · Work")

A view is "you", "all", or an account's service name. The window asks for chats by it
(services()) and the title says it (name())."""

from gi.repository import Gtk

from mars_shell.shared import menu
from mars_shell.shared.rows import box, label

from .apps import GLYPH_ALL, GLYPH_FOR_YOU, app_of
from .client import CONNECTED
from .look import GLYPH_DOWN

YOU, ALL = "you", "all"


def account_name(service, services: list) -> str:
    """An account's line: the app, and with two of the same app, which one."""
    app = app_of(service.name)
    twins = [s for s in services if app_of(s.name) is app]
    if len(twins) > 1 and service.account:
        return f"{app.name} · {service.account}"
    return app.name


class Switcher(Gtk.Button):
    """on_switch(view): a view was chosen. unread(view) -> int: what the menu shows beside it."""

    def __init__(self, services, on_switch, unread):
        super().__init__(css_classes=["plain", "switcher"])  # (the list's width: its menu opens inside it)
        self.services, self.on_switch, self.unread = services, on_switch, unread
        self.view = YOU
        self.words = label("", "headline")
        inside = box(False, spacing=6, halign=Gtk.Align.START)
        inside.append(self.words)
        inside.append(label(GLYPH_DOWN, "glyph", "chevron"))
        self.set_child(inside)
        self.connect("clicked", lambda _b: menu.under(self, self.choices))
        self.say()

    def accounts(self) -> list:
        return [s for s in self.services.list if s.state == CONNECTED]

    def name(self, view: str | None = None) -> str:
        view = view or self.view
        if view == YOU:
            return "For you"
        if view == ALL:
            return "All"
        service = self.services.get(view)
        return account_name(service, self.accounts()) if service else view

    def services_for(self, view: str | None = None) -> list:
        """The connected accounts this view asks for chats."""
        view = view or self.view
        return [s for s in self.accounts() if view in (YOU, ALL) or s.name == view]

    def say(self, title: str | None = None) -> None:
        """The title: the view's name, or something shown in its place ("Archived")."""
        self.words.set_label(title or self.name())

    def set_view(self, view: str) -> None:
        if view not in (YOU, ALL) and self.services.get(view) is None:
            view = YOU  # (its account went away)
        self.view = view
        self.say()

    def choices(self) -> list:
        def line(view: str, glyph: str) -> tuple:
            n = self.unread(view)
            current = ("current",) if view == self.view else ()
            return ((glyph, self.name(view), str(n) if n else ""), lambda: self.pick(view), *current)
        out = [line(YOU, GLYPH_FOR_YOU), line(ALL, GLYPH_ALL)]
        accounts = self.accounts()
        if accounts:
            out.append(None)
            out += [line(s.name, app_of(s.name).glyph) for s in accounts]
        return out

    def pick(self, view: str) -> None:
        self.set_view(view)
        self.on_switch(view)
