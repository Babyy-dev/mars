"""The Inbox window's Accounts page: the accounts there are (one per inbox daemon running),
and the apps that can still be added.

    Accounts
    Your Accounts
    ( ) Telegram     +91…                      ● Connected   Remove…
    (󰖣) WhatsApp     Not linked yet             ● Waiting for a scan
         [QR]  Link with your phone
               1 Open WhatsApp on your phone …             Cancel
    Add an Account
    ( ) Telegram     Link it with the app on your phone          Add

An account waiting on you (a code to scan, its password, signed out by the phone) opens
what it asks for under its row, as the shared rows do (.ask). Adding starts the app's
daemon (accounts.add); it shows up as an account a moment later, with its code.

Drawn again only when something it shows changes (not on every unread count), so a
password being typed and a Remove menu being asked stay put; a new code to scan is
swapped into the one already showing."""

from gi.repository import GLib, Gtk

from mars_shell.panels.wifi.qr import QrCode
from mars_shell.shared import menu
from mars_shell.shared.elastic import elastic
from mars_shell.shared.rows import TEXT_INDENT, Group, Row, box, label
from mars_shell.shared.spinner import Spinner
from mars_shell.shared.tokens import INNER, PILL, QUIET_ALPHA, SECONDARY_ALPHA, TERTIARY_ALPHA

from . import accounts
from .apps import APPS, app_of
from .client import CONNECTED, LOGGED_OUT, PAIRING, PASSWORD, WAITING
from .look import GLYPH_INBOX

WIDTH = 560          # px, the page's column (the pane is wider; settings read best narrow)
QR_SIZE = 240        # px, about: the code to scan (a phone reads it from across a desk)
ADD_TIMEOUT_S = 30   # an added app that never shows up stops saying "Starting…"
LOGOUT_WAIT_S = 8    # removing waits this long for the daemon to sign out, then goes anyway

CSS = f"""
/* the Accounts page (accounts_page.py) */
.accounts-page {{ padding: 36px 0 32px; }}
.accounts-page .intro {{ margin: 4px 10px 22px; }}
/* an app's glyph on a badge tinted its own colour (the glyph's colour is apps.CSS's) */
""" + "".join(f".accounts-page .{app.css} .lead.badge {{ background-color: alpha(@{app.color}, 0.16); }}\n"
              for app in APPS.values()) + f"""
/* how an account stands: a dot (on, waiting on you, signed out) or a spinner, and a word */
.accounts-page .state {{ margin-left: 8px; }}
.accounts-page .state .dot {{ min-width: 7px; min-height: 7px; border-radius: {PILL}px; margin-right: 7px;
  background-color: alpha(@fg, {QUIET_ALPHA}); }}
.accounts-page .state .dot.on {{ background-color: @accent; }}
.accounts-page .state .dot.attention {{ background-color: @orange; }}
.accounts-page .state .dot.alert {{ background-color: @red; }}
.accounts-page .state spinner {{ margin: 0 6px 0 0; }}
/* what a waiting account asks for, under its row */
.accounts-page .ask {{ padding: 4px 14px 14px {TEXT_INDENT}px; }}
.accounts-page .ask .buttons {{ margin-top: 12px; }}
.accounts-page .ask entry.field {{ margin-top: 10px; }}
.accounts-page .ask .hint {{ margin-top: 6px; }}
/* the code to scan: black on white whatever the theme (a camera wants that) */
.qrtile {{ background-color: white; border-radius: {INNER}px; padding: 14px; }}
.qrtile .qr {{ color: black; }}
.steps {{ margin-left: 22px; }}
.steps .step {{ margin-top: 8px; }}
.steps .step-n {{ min-width: 20px; font-weight: 600; color: alpha(@fg, {TERTIARY_ALPHA}); }}
.steps .step-text {{ color: alpha(@fg, {SECONDARY_ALPHA}); }}
"""

# how an account stands: (dot class, or None for a spinner; the word)
STATES = {
    CONNECTED: ("on", "Connected"),
    PAIRING: ("attention", "Waiting for a scan"),
    PASSWORD: ("attention", "Needs its password"),
    LOGGED_OUT: ("alert", "Signed out"),
}
CONNECTING = (None, "Connecting…")


def unit_id(name: str) -> str:
    """The unit an account's daemon runs as (accounts.KNOWN), from its name on the bus."""
    return next((i for i, known, _steps in accounts.KNOWN if known.lower() == name.lower()), name.lower())


class AccountsPage(Gtk.Box):
    """on_linked(service): an account this page showed being linked is connected now (the
    window goes on to its chats)."""

    def __init__(self, services, on_linked=None):
        super().__init__(orientation=Gtk.Orientation.VERTICAL)
        self.services, self.on_linked = services, on_linked
        self.asking = None       # the Remove menu, while it asks (nothing is redrawn under it)
        self.adding = {}         # unit id -> its timeout, from Add until its daemon shows up
        self.removing = set()    # names of accounts on their way out
        self.failed = {}         # unit id or name -> what went wrong, said on its row
        self.linking = set()     # names of accounts being linked, as last drawn
        self.drawn = None        # what the page shows, as last drawn (layout())
        self.codes = {}          # name -> its QrCode, while it waits for a scan
        self.column = box(True, "accounts-page", halign=Gtk.Align.CENTER, valign=Gtk.Align.START,
                          width_request=WIDTH)
        scroller = Gtk.ScrolledWindow(child=self.column, hscrollbar_policy=Gtk.PolicyType.NEVER, vexpand=True)
        wrap = elastic(scroller)
        wrap.set_vexpand(True)
        self.append(wrap)

    # ── drawing ──

    def open(self) -> None:
        """As the page is shown: drawn fresh (the inbox may have been built meanwhile)."""
        self.linking = set()
        self.drawn = None
        self.refresh()

    def refresh(self) -> None:
        """The accounts as they are now. Waits while the Remove menu asks (its close comes
        back here)."""
        services = self.services.list
        names = {s.name for s in services}
        # Add's wait ends when its daemon is on the bus; a removal's when it's gone
        for unit in [u for u in self.adding if any(unit_id(n) == u for n in names)]:
            GLib.source_remove(self.adding.pop(unit))
        self.removing &= names
        now = {s.name for s in services if s.state in WAITING}
        for service in services:
            if service.name in self.linking and service.state == CONNECTED and self.on_linked:
                self.linking.discard(service.name)
                self.on_linked(service)
                return  # (the window goes to its chats: drawn as it comes back)
        if self.asking is not None:
            return
        self.linking = now
        layout = self.layout(services)
        if layout == self.drawn:
            for service in services:  # (a code is good for seconds: the new one, in place)
                if (code := self.codes.get(service.name)) is not None and service.pairing_code:
                    code.set_text(service.pairing_code)
            return
        self.drawn = layout
        self.draw(services)

    def layout(self, services: list) -> tuple:
        """What the page shows (a new code to scan is drawn in place, not counted)."""
        if not accounts.installed():
            return ("building",)
        return (tuple((s.name, s.state, s.account, s.state == PAIRING and bool(s.pairing_code),
                       s.pairing_code if s.state == PASSWORD else "") for s in services),
                tuple(sorted(self.adding)), tuple(sorted(self.removing)), tuple(sorted(self.failed.items())))

    def draw(self, services: list) -> None:
        page = self.column
        while child := page.get_first_child():
            page.remove(child)
        self.codes = {}
        page.append(label("Accounts", "display", margin_start=10))
        if not accounts.installed():
            page.append(label("Its accounts can be added once it's ready.", "sub", "intro"))
            group = Group(page)
            group.add(Row("Building the inbox", lead=GLYPH_INBOX, size="tall",
                          sub="The first build takes a few minutes after setup. Open this again then.").widget)
            return
        page.append(label("Each one is linked to its app on your phone, and its chats come here.",
                          "sub", "intro", wrap=True, max_width_chars=1))
        if services:
            page.append(label("Your Accounts", "header", "first"))
            group = Group(page)
            for service in services:
                row, ask = self.account(service)
                group.add(row)
                if ask is not None:  # (part of its row: no hairline between them)
                    group.box.append(ask)
        here = {s.name.lower() for s in services}
        addable = [(i, name, steps) for i, name, steps in accounts.KNOWN if name.lower() not in here]
        if addable:
            page.append(label("Add an Account", "header", *(() if services else ("first",))))
            group = Group(page)
            for unit, name, _steps in addable:
                group.add(self.addable(unit, name).widget)
        else:  # (why there's nothing to add)
            page.append(label("Every app the inbox works with is added.", "footer"))

    # ── an account ──

    def account(self, service) -> tuple[Gtk.Widget, Gtk.Widget | None]:
        """Its row, and what it asks for under it (None for nothing)."""
        app = app_of(service.name)
        removing = service.name in self.removing
        dot, word = (None, "Removing…") if removing else STATES.get(service.state, CONNECTING)
        if service.state == PAIRING and not service.pairing_code and not removing:
            dot, word = None, "Getting a code…"
        state = box(False, "state", valign=Gtk.Align.CENTER)
        if dot is None:
            state.append(Spinner(True, valign=Gtk.Align.CENTER))
        else:
            state.append(Gtk.Box(css_classes=["dot", dot], valign=Gtk.Align.CENTER))
        state.append(label(word, "sub"))
        linked = bool(service.account)
        sub = service.account or {CONNECTED: "Linked", LOGGED_OUT: "Signed out by your phone"}.get(
            service.state, "Not linked yet")
        if why := self.failed.get(service.name):
            sub = why
        trail = None
        if removing:
            pass
        elif service.state == CONNECTED or (linked and service.state not in WAITING + (LOGGED_OUT,)):
            trail = self.remove_button(service, "Remove…")
        elif service.state not in WAITING + (LOGGED_OUT,) or (service.state == PAIRING and not service.pairing_code):
            trail = self.remove_button(service, "Cancel")
        row = Row(app.name, lead=app.glyph, lead_cls="badge", sub=sub, extra=state, trail=trail, size="tall")
        row.widget.add_css_class(app.css)
        row.lead.add_css_class("app-glyph")
        if why:
            row.sub.add_css_class("error")
        ask = None
        if removing:
            pass
        elif service.state == PAIRING and service.pairing_code:
            ask = self.scan(service)
        elif service.state == PASSWORD:
            ask = self.password(service)
        elif service.state == LOGGED_OUT:
            ask = self.signed_out(service)
        return row.widget, ask

    def scan(self, service) -> Gtk.Widget:
        """The code to scan, beside how to get the phone to it."""
        ask = box(False, "ask")
        tile = box(False, "qrtile", valign=Gtk.Align.START)
        code = QrCode(target=QR_SIZE)
        code.set_text(service.pairing_code)
        self.codes[service.name] = code
        tile.append(code)
        ask.append(tile)
        steps = box(True, "steps", hexpand=True)
        steps.append(label("Link with your phone", "title"))
        known = next((s for _i, name, s in accounts.KNOWN if name.lower() == service.name.lower()),
                     ("Open the app on your phone", "Find its linked devices", "Point your phone at this code"))
        for n, text in enumerate(known, 1):
            line = box(False, "step")
            line.append(label(str(n), "step-n", "num", valign=Gtk.Align.START))
            line.append(label(text, "step-text", wrap=True, max_width_chars=1, hexpand=True))
            steps.append(line)
        steps.append(box(False, vexpand=True))  # (Cancel at the bottom, level with the code's)
        steps.append(self.buttons(self.remove_button(service, "Cancel")))
        ask.append(steps)
        return ask

    def password(self, service) -> Gtk.Widget:
        """Two-step verification: the account's password, with its hint."""
        ask = box(True, "ask")
        ask.append(label("This account has a password too: two-step verification is on.", "sub", wrap=True,
                         max_width_chars=1))
        entry = Gtk.PasswordEntry(show_peek_icon=True, css_classes=["field"], placeholder_text="Password")
        ask.append(entry)
        if hint := service.pairing_code:
            ask.append(label(f"Hint: {hint}", "caption", "hint", wrap=True, max_width_chars=1))
        note = label("", "error", "hint", wrap=True, max_width_chars=1, visible=False)
        ask.append(note)
        go = Gtk.Button(label="Sign In", css_classes=["primary"], sensitive=False)
        entry.connect("changed", lambda e: go.set_sensitive(bool(e.get_text())))

        def sign_in(*_a) -> None:
            text = entry.get_text()
            if not text or not go.get_sensitive():
                return
            go.set_sensitive(False)
            note.set_visible(False)

            def failed(why: str) -> None:
                go.set_sensitive(True)
                note.set_label(why)
                note.set_visible(True)
                entry.grab_focus()
            service.password(text, failed=failed)
        entry.connect("activate", sign_in)
        go.connect("clicked", sign_in)
        ask.append(self.buttons(self.remove_button(service, "Cancel"), go))
        GLib.idle_add(lambda: entry.grab_focus() and False)
        return ask

    def signed_out(self, service) -> Gtk.Widget:
        """The phone unlinked this computer: link it again, or let it go."""
        ask = box(True, "ask")
        ask.append(label("Your phone no longer lists this computer. Link it again to get its chats back.",
                         "sub", wrap=True, max_width_chars=1))
        again = Gtk.Button(label="Link Again", css_classes=["primary"])
        again.connect("clicked", lambda _b: self.add(unit_id(service.name), service.name))
        ask.append(self.buttons(self.remove_button(service, "Remove…"), again))
        return ask

    @staticmethod
    def buttons(*buttons: Gtk.Widget) -> Gtk.Box:
        """A waiting account's choices, at the end of what it asks: the last one the main one."""
        row = box(False, "buttons", spacing=8, halign=Gtk.Align.END)
        for button in buttons:
            row.append(button)
        return row

    # ── adding ──

    def addable(self, unit: str, name: str) -> Row:
        app = app_of(name)
        if unit in self.adding:
            row = Row(name, lead=app.glyph, lead_cls="badge", sub="Starting…", sub_lead=Spinner(True), size="tall")
            row.widget.add_css_class("pending")
        else:
            why = self.failed.get(unit)
            row = Row(name, lead=app.glyph, lead_cls="badge", sub=why or "Link it with the app on your phone",
                      extra=label("Add", "accent", "strong", valign=Gtk.Align.CENTER), size="tall",
                      on_click=lambda: self.add(unit, unit))
            if why:
                row.sub.add_css_class("error")
        row.widget.add_css_class(app.css)
        row.lead.add_css_class("app-glyph")
        return row

    def add(self, unit: str, key: str) -> None:
        """Start its daemon (key: where a failure is said, the unit's row or the account's)."""
        if unit in self.adding:
            return
        self.failed.pop(key, None)

        def gave_up() -> bool:
            self.adding.pop(unit, None)
            self.failed[key] = "It didn't start. Try again."
            self.refresh()
            return GLib.SOURCE_REMOVE
        self.adding[unit] = GLib.timeout_add_seconds(ADD_TIMEOUT_S, gave_up)

        def started(ok: bool) -> None:
            if not ok and unit in self.adding:
                GLib.source_remove(self.adding.pop(unit))
                self.failed[key] = "Couldn't start it. Try again."
                self.refresh()
        self.refresh()
        accounts.add(unit, then=started)

    # ── removing ──

    def remove_button(self, service, text: str) -> Gtk.Button:
        """Removing asks first (in a menu under the button), then signs out; Cancel (an
        account not linked yet) doesn't."""
        button = Gtk.Button(label=text, css_classes=["plain", "filled"] if text == "Cancel" else ["plain"],
                            valign=Gtk.Align.CENTER)
        if text == "Cancel":
            button.connect("clicked", lambda _b: self.remove(service))
        else:
            def ask(b) -> None:
                self.asking = menu.under(b, lambda: [("Remove", lambda: self.remove(service), "danger")],
                                         heading=f"Remove {app_of(service.name).name}? The phone unlinks this computer")
                if self.asking is not None:
                    self.asking.connect("closed", lambda _p: self.asked())
            button.connect("clicked", ask)
        return button

    def asked(self) -> None:
        """The Remove menu is away: the accounts as they are now (what changed under it)."""
        self.asking = None
        if self.get_mapped():
            self.refresh()

    def remove(self, service) -> None:
        unit = unit_id(service.name)
        self.removing.add(service.name)
        self.failed.pop(service.name, None)

        def done(ok: bool) -> None:
            if not ok and service.name in self.removing:
                self.removing.discard(service.name)
                self.failed[service.name] = "Couldn't remove it. Try again."
                self.refresh()
        # signed out by the daemon itself where it can; either way the unit goes
        if service.state == CONNECTED:
            # once: when the daemon has answered, or after a while if it never does (a
            # second, late removal would take away an account added again meanwhile)
            removed = []

            def gone(*_a) -> bool:
                if not removed:
                    removed.append(True)
                    accounts.remove(unit, then=done)
                return GLib.SOURCE_REMOVE
            service.logout(gone, failed=gone)
            GLib.timeout_add_seconds(LOGOUT_WAIT_S, gone)
        else:
            accounts.remove(unit, then=done)
        self.refresh()
