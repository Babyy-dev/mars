"""The notification center (SUPER+Q, the bar's logo) and everything that happens to a
notification: the D-Bus server hands it here, it's toasted (unless Do Not Disturb, or
the center is open), kept in the history, and acted on.

  mars-shell toggle notifications                 the center
  mars-shell send notifications dismiss-latest    the newest toast (SUPER+,)
  mars-shell send notifications dismiss-all       every toast (SUPER+SHIFT+,)
  mars-shell send notifications dnd [on|off|toggle]
  mars-shell send notifications clear             empty the history

In the center: Esc or a click outside closes it. A card: click for the app's default
action, right-click or its x to dismiss it."""

import subprocess

from gi.repository import Gdk, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.elastic import elastic
from mars_shell.shared.motion import Presence
from mars_shell.shared.tokens import CONTROL, FILL, HOVER, INNER, PILL, SECONDARY_ALPHA
from mars_shell.shared.window import GAP, WAYBAR_HEIGHT, layer_window, on_click_outside

from .card import GLYPH_BELL, Card
from .model import CRITICAL, HISTORY_MAX, load_dnd, save_dnd
from .server import DISMISSED, Server
from .toasts import WIDTH, Toasts

GLYPH_MOON = "\U000F0594"
GLYPH_CLEAR = "\U000F0156"
CENTER_HEIGHT = 640  # px, most the list takes before it scrolls

CSS = f"""
/* the center */
.main {{ padding: 10px; }}  /* a shared .glass */
.head {{ padding: 4px 4px 8px 8px; }}
.head .headline {{ margin-right: 8px; }}
button.icon.dnd {{ min-width: 28px; min-height: 28px; border-radius: {PILL}px; }}
button.icon.dnd label {{ font-size: 15px; }}
button.icon.dnd.on {{ background-color: @accent; }}
button.icon.dnd.on label {{ color: @bg; }}
.dnd-note {{ padding: 0 8px 8px; }}
.dnd-note .glyph {{ color: @accent; font-size: 13px; min-width: 0; margin-right: 6px; }}
.app-head {{ padding: 10px 8px 4px; }}
.app-head button.plain {{ padding: 0 6px; min-height: 20px; }}
.app-head button.plain label {{ font-size: 11px; color: alpha(@fg, {SECONDARY_ALPHA}); }}
.list {{ padding-bottom: 2px; }}
.nothing {{ padding: 48px 0 52px; }}
.nothing .glyph {{ font-size: 30px; min-width: 0; color: alpha(@fg, 0.3); margin-bottom: 8px; }}

/* a notification, in a toast (.glass) or in the list (.fill): corners nest (24 - 10) */
.note {{ padding: 12px 14px 12px 12px; border-radius: {INNER}px; }}
.note.glass {{ border-radius: 24px; padding: 14px 16px 14px 14px; }}
.note.fill  {{ background-color: alpha(@fg, {FILL}); margin-top: 6px; transition: background-color 150ms ease; }}
.note.fill:hover {{ background-color: alpha(@fg, {FILL + HOVER}); }}
.note.critical .summary {{ color: @red; }}
.note .summary {{ font-weight: 600; margin-top: 1px; }}
.note .body {{ color: alpha(@fg, 0.75); margin-top: 1px; }}
.note .thumb {{ border-radius: {CONTROL}px; }}
.note .bell {{ font-size: 22px; min-width: 0; color: alpha(@fg, 0.5); }}
.note .actions {{ margin-top: 8px; }}
.note .actions button.pill {{ padding: 2px 12px; }}
.note button.close {{
  background-color: alpha(@bg, 0.9); border: 1px solid alpha(@fg, 0.16); box-shadow: none; outline: none;
  border-radius: {PILL}px; min-width: 20px; min-height: 20px; padding: 0; margin: -4px 0 0 -4px;
  opacity: 0; transition: opacity 120ms ease;
}}
.note button.close label {{ font-family: 'GeistMono Nerd Font Propo'; font-size: 10px; color: alpha(@fg, 0.8); }}
.note:hover button.close {{ opacity: 1; }}
.note button.close:hover {{ background-color: @bg; }}

/* the toasts' stack: room for each card's shadow */
.toasts revealer > * {{ padding: 8px 20px 4px 8px; }}
"""


class NotificationsPanel(Panel):
    name = "notifications"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.history = []        # Notes, newest first
        self.dnd = load_dnd()
        self.server = None
        self.toasts = None
        self.cards = []          # the center's cards, while it's open

    # ── startup: the bus name and the toasts exist from the host's start ──

    def on_preload(self):
        self.toasts = Toasts(self.host, self)
        self.server = Server(self.notify, self.closed_by_app)
        self.server.start()

    # ── the center ──

    def build(self):
        win = self.win = layer_window(self.host, "notifications")
        root = Gtk.Box()
        win.set_child(root)
        on_click_outside(root, self.hide)

        main = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["glass", "main"], width_request=WIDTH + 20)
        head = Gtk.Box(css_classes=["head"], spacing=6)
        head.append(Gtk.Label(label="Notifications", css_classes=["headline"], xalign=0, hexpand=True))
        self.dnd_button = Gtk.Button(label=GLYPH_MOON, css_classes=["icon", "dnd"], valign=Gtk.Align.CENTER)
        self.dnd_button.connect("clicked", lambda _b: self.set_dnd(not self.dnd))
        head.append(self.dnd_button)
        self.clear_button = Gtk.Button(label="Clear All", css_classes=["plain"], valign=Gtk.Align.CENTER)
        self.clear_button.connect("clicked", lambda _b: self.clear())
        head.append(self.clear_button)
        main.append(head)

        self.dnd_note = Gtk.Box(css_classes=["dnd-note"])
        self.dnd_note.append(Gtk.Label(label=GLYPH_MOON, css_classes=["glyph"]))
        self.dnd_note.append(Gtk.Label(label="Do Not Disturb is on: new ones arrive here quietly",
                                       css_classes=["meta"], xalign=0, wrap=True))
        main.append(self.dnd_note)

        self.list = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["list"])
        self.scroller = Gtk.ScrolledWindow(child=self.list, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                           propagate_natural_height=True, max_content_height=CENTER_HEIGHT)
        main.append(elastic(self.scroller))
        self.nothing = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["nothing"])
        self.nothing.append(Gtk.Label(label=GLYPH_BELL, css_classes=["glyph"]))
        self.nothing.append(Gtk.Label(label="No Notifications", css_classes=["meta"]))
        main.append(self.nothing)

        self.presence = Presence(main, origin=(0.0, 0.0), lift=-8)
        for prop, value in (("halign", Gtk.Align.START), ("valign", Gtk.Align.START),
                            ("margin-top", WAYBAR_HEIGHT + GAP), ("margin-start", GAP)):
            self.presence.set_property(prop, value)
        root.append(self.presence)

    def on_show(self, _args):
        if self.toasts:
            self.toasts.clear()  # they're in here now
        self.render()
        self.every(30_000, lambda: [c.tick() for c in self.cards])

    def on_hide(self):
        self.empty_list()

    def empty_list(self):
        while child := self.list.get_first_child():
            self.list.remove(child)
        self.cards = []

    def render(self):
        """The history grouped by app, the group with the newest first."""
        if not self.built:
            return
        self.empty_list()
        self.dnd_note.set_visible(self.dnd)
        (self.dnd_button.add_css_class if self.dnd else self.dnd_button.remove_css_class)("on")
        self.dnd_button.set_tooltip_text("Turn off Do Not Disturb" if self.dnd else "Do Not Disturb")
        groups: dict[str, list] = {}
        for note in self.history:
            groups.setdefault(note.app_id or note.app, []).append(note)
        for key, notes in groups.items():
            head = Gtk.Box(css_classes=["app-head"])
            head.append(Gtk.Label(label=notes[0].app, css_classes=["heading"], xalign=0, hexpand=True))
            if len(groups) > 1:
                clear = Gtk.Button(label="Clear", css_classes=["plain"])
                clear.connect("clicked", lambda _b, k=key: self.clear(k))
                head.append(clear)
            self.list.append(head)
            for note in notes:
                card = Card(note, self, glass=False)
                self.cards.append(card)
                self.list.append(card)
        self.scroller.set_visible(bool(self.history))
        self.nothing.set_visible(not self.history)
        self.clear_button.set_visible(bool(self.history))

    # ── arriving and leaving ──

    def notify(self, note, replaced: bool):
        old = next((i for i, n in enumerate(self.history) if n.id == note.id), None)
        if old is not None:
            self.history.pop(old)
        if not note.transient:
            self.history.insert(0, note)
            for gone in self.history[HISTORY_MAX:]:
                self.server.closed(gone.id, DISMISSED)
            del self.history[HISTORY_MAX:]
        if self.shown:
            self.render()
        elif self.toasts and (not self.dnd or note.urgency == CRITICAL):
            self.toasts.show(note, replaced)
        elif note.transient:
            self.server.closed(note.id, DISMISSED)

    def closed_by_app(self, note_id: int):
        self.forget(note_id)

    def forget(self, note_id: int):
        """Out of the history and off the screen (no signal: the caller sends it)."""
        self.history = [n for n in self.history if n.id != note_id]
        if self.toasts:
            self.toasts.remove(note_id)
        if self.shown:
            self.render()

    def expired(self, note):
        """A toast's time is up: it stays in the center (a transient one is just gone)."""
        if note.transient:
            self.server.closed(note.id, DISMISSED)

    # ── what a card does (Card's handlers) ──

    def activate(self, note):
        if note.default:
            self.server.invoke(note.id, "default", self.activation_token())
            if not note.resident:
                self.dismiss(note)
            if self.shown:
                self.hide()
        elif self.toasts and note.id in self.toasts.items:
            self.toasts.remove(note.id)  # a toast without an action: clicking puts it away

    def action(self, note, key: str):
        self.server.invoke(note.id, key, self.activation_token())
        if not note.resident:
            self.dismiss(note)

    def copy_code(self, note):
        subprocess.run(["wl-copy", "--", note.code])
        osd = self.host.panels.get("osd")
        if osd:
            osd.on_command(["show", "edit-copy-symbolic", f"Copied {note.code}"])
        if self.toasts and note.id in self.toasts.items:
            self.toasts.remove(note.id)

    def dismiss(self, note):
        self.forget(note.id)
        self.server.closed(note.id, DISMISSED)

    def clear(self, app_id: str | None = None):
        for note in [n for n in self.history if app_id is None or (n.app_id or n.app) == app_id]:
            self.dismiss(note)

    @staticmethod
    def activation_token() -> str | None:
        """An xdg-activation token, so the app may raise its window (Wayland won't let a
        program take focus on its own)."""
        try:
            return Gdk.Display.get_default().get_app_launch_context().get_startup_notify_id(None, [])
        except Exception:
            return None

    # ── Do Not Disturb, and commands ──

    def set_dnd(self, on: bool):
        self.dnd = on
        save_dnd(on)
        if on and self.toasts:
            for note_id, toast in list(self.toasts.items.items()):
                if toast.note.urgency != CRITICAL:
                    self.toasts.expire(note_id)
        self.render()
        osd = self.host.panels.get("osd")
        if osd and not self.shown:
            osd.on_command(["show", "notifications-disabled-symbolic" if on else "preferences-system-notifications-symbolic",
                            "Do Not Disturb On" if on else "Do Not Disturb Off"])

    def on_command(self, args):
        word = args[0] if args else ""
        if word == "dismiss-latest" and self.toasts:
            newest = self.toasts.newest()
            if newest is not None:
                self.toasts.expire(newest)
        elif word == "dismiss-all" and self.toasts:
            for note_id in list(self.toasts.items):
                self.toasts.expire(note_id)
        elif word == "dnd":
            how = args[1] if len(args) > 1 else "toggle"
            self.set_dnd(not self.dnd if how == "toggle" else how == "on")
        elif word == "clear":
            self.clear()

    def on_key(self, name, state):
        if name == "Delete" and state & Gdk.ModifierType.CONTROL_MASK:
            self.clear()
            return True
        return False
