"""The notification center (SUPER+Q, the bar's logo) and everything that happens to a
notification: the D-Bus server hands it here, it's toasted (unless Do Not Disturb, or
the center is open), kept in the history, and acted on. Unless another panel shows it
already (quiet()): then it's let go at once, neither toasted nor kept.

  mars-shell toggle notifications                 the center
  mars-shell send notifications dismiss-latest    the newest toast (SUPER+,)
  mars-shell send notifications dismiss-all       every toast (SUPER+SHIFT+,)
  mars-shell send notifications dnd [on|off|toggle]
  mars-shell send notifications clear             empty the history

In the center: Esc or a click outside closes it. A card: click for the app's default
action; swipe it sideways, right-click it or hover and click its x to dismiss it."""

import subprocess

from gi.repository import Gdk, GLib, Gtk, Pango

from mars_shell.panel import Panel
from mars_shell.shared.elastic import elastic
from mars_shell.shared.rows import box, label
from mars_shell.shared.tokens import (CARD, CONTROL, FILL, HOVER, INNER, PAD, SHADOW_PACKED_ROOM,
                                     STATE_MS)
from mars_shell.shared.window import popover

from .card import GLYPH_BELL, Card
from .model import CRITICAL, DEFAULT_TIMEOUT, HISTORY_MAX, NORMAL, Note, load_dnd, save_dnd
from .server import DISMISSED, EXPIRED, Server
from .toasts import WIDTH, Toasts

GLYPH_MOON = "\U000F0594"
QUIET_WAIT_MS = 300  # how long a "maybe" (see quiet()) holds a notification back
GLYPH_CLEAR = "\U000F0156"
CENTER_HEIGHT = 640  # px, most the list takes before it scrolls

CSS = f"""
/* the center: a shared .glass.padded; a headline with Do Not Disturb as a shared
   button.pill (filled when on, like the media panel's tabs), each app a shared .headerbox,
   the empty state .glyph.vacant */
.head {{ padding: 2px 0 0 10px; }}  /* the headline in line with the headers' text */
.head button.pill label.mono {{ margin-right: 5px; }}
.headerbox button.plain {{ padding: 0 8px; min-height: 24px; }}  /* Clear, on the header's line */
button.clear-all {{ margin-top: 8px; }}

/* a notification, in a toast (.glass) or in the list (.fill): corners nest (24 - 10).
   Each is a shared Swipe (.swipe), so the gap between them is on the card inside: it
   folds away with the card's room when one is swiped off */
.note {{ border-radius: {INNER}px; padding: 12px 14px 12px 12px; }}
.note.glass {{ border-radius: {CARD}px; padding: 14px 16px 14px 14px; }}
.note.fill  {{ background-color: alpha(@fg, {FILL}); transition: background-color {STATE_MS}ms ease; }}
.swipe + .swipe > .note.fill {{ margin-top: 6px; }}
.note.fill:hover {{ background-color: alpha(@fg, {FILL + HOVER}); }}
.note.critical .summary {{ color: @red; }}
.note .summary {{ font-weight: 600; margin-top: 1px; }}
.note .body {{ color: alpha(@fg, 0.75); margin-top: 1px; }}
.note .thumb {{ border-radius: {CONTROL}px; }}
.note .bell {{ font-size: 22px; min-width: 0; color: alpha(@fg, 0.5); }}
.note .actions {{ margin-top: 8px; }}
.note .actions button.pill {{ padding: 2px 12px; }}
/* the x: a shared button.icon in the time's place, the two crossfading on hover. Its
   negative margins keep the caption line's height (and the glyph over the time's end) */
.note .when, .note button.close {{ transition: opacity {STATE_MS}ms ease; }}
.note button.close {{ opacity: 0; margin: -5px -6px -5px 0; }}
.note:hover .when {{ opacity: 0; }}
.note:hover button.close {{ opacity: 1; }}

/* the toasts' stack: 12px between cards, and room for their shadow (.glass.packed) to the
   right and below (the revealers don't clip: toasts.py) */
.toasts {{ padding-bottom: {SHADOW_PACKED_ROOM[2] - 4}px; }}
.toasts revealer > * {{ padding: 8px {SHADOW_PACKED_ROOM[0]}px 4px 8px; }}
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
        self.quieters = []       # see quiet()

    # ── startup: the bus name and the toasts exist from the host's start ──

    def on_preload(self):
        self.toasts = Toasts(self.host, self)
        self.server = Server(self.notify, self.closed_by_app)
        self.server.start()

    # ── the center ──

    def build(self):
        main = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["glass", "padded"],
                       width_request=WIDTH + 2 * PAD)
        head = box(False, "head")
        head.append(label("Notifications", "headline", hexpand=True, valign=Gtk.Align.CENTER))
        inner = box(False)
        inner.append(label(GLYPH_MOON, "mono"))
        inner.append(label("Do Not Disturb"))
        self.dnd_button = Gtk.Button(child=inner, css_classes=["pill"], valign=Gtk.Align.CENTER)
        self.dnd_button.connect("clicked", lambda _b: self.set_dnd(not self.dnd))
        head.append(self.dnd_button)
        main.append(head)

        self.list = box(True)
        self.scroller = Gtk.ScrolledWindow(child=self.list, hscrollbar_policy=Gtk.PolicyType.NEVER,
                                           propagate_natural_height=True, max_content_height=CENTER_HEIGHT)
        main.append(elastic(self.scroller))
        self.clear_button = Gtk.Button(label="Clear All", css_classes=["plain", "filled", "clear-all"])
        self.clear_button.connect("clicked", lambda _b: self.clear())
        main.append(self.clear_button)

        self.nothing = box(True)
        self.nothing.append(label(GLYPH_BELL, "glyph", "vacant", xalign=0.5, margin_top=36, margin_bottom=6))
        self.nothing.append(label("No notifications", "meta", xalign=0.5, margin_bottom=36))
        main.append(self.nothing)
        popover(self, main, side="start")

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
        (self.dnd_button.add_css_class if self.dnd else self.dnd_button.remove_css_class)("active")
        self.dnd_button.set_tooltip_text("On: new ones arrive here quietly" if self.dnd else None)
        groups: dict[str, list] = {}
        for note in self.history:
            groups.setdefault(note.app_id or note.app, []).append(note)
        for key, notes in groups.items():
            head = box(False, "headerbox")
            head.append(label(notes[0].app, "header", hexpand=True, ellipsize=Pango.EllipsizeMode.END))
            clear = Gtk.Button(label="Clear", css_classes=["plain"], valign=Gtk.Align.CENTER)
            clear.connect("clicked", lambda _b, k=key: self.clear(k))
            head.append(clear)
            self.list.append(head)
            for note in notes:
                card = Card(note, self, glass=False)
                self.cards.append(card)
                self.list.append(card)
        self.scroller.set_visible(bool(self.history))
        self.nothing.set_visible(not self.history)
        self.clear_button.set_visible(len(groups) > 1)  # one app: its own Clear is all of them

    # ── arriving and leaving ──

    def quiet(self, fn) -> None:
        """For a panel that shows some notifications' news itself (the Claude pop-up, for
        Claude Code's own "Claude needs your permission"). fn(note) says: True, it's shown
        already (then the notification goes at once, neither toasted nor kept), False, or
        None, maybe (it's the kind, but what it's about hasn't reached the panel yet: it's
        asked again QUIET_WAIT_MS later, and then a maybe is a no)."""
        self.quieters.append(fn)

    def quieted(self, note, again: bool) -> bool | None:
        verdicts = []
        for fn in self.quieters:
            try:
                verdicts.append(fn(note))
            except Exception as e:  # a broken quieter mustn't eat notifications
                print(f"mars-shell: notifications: quieter: {e!r}", flush=True)
        if True in verdicts:
            return True
        return None if not again and None in verdicts else False

    def notify(self, note, replaced: bool, again: bool = False):
        if again and note.id not in self.server.live:
            return  # closed by its app while held back
        quiet = self.quieted(note, again)
        if quiet is None:
            GLib.timeout_add(QUIET_WAIT_MS, lambda: self.notify(note, replaced, again=True) and False)
            return
        if quiet:
            self.forget(note.id)  # (what it replaced too)
            self.server.closed(note.id, EXPIRED)
            return
        old = next((i for i, n in enumerate(self.history) if n.id == note.id), None)
        if old is not None:
            self.history.pop(old)
        if not note.transient:
            self.history.insert(0, note)
            for gone in self.history[HISTORY_MAX:]:
                self.server.closed(gone.id, DISMISSED)
            del self.history[HISTORY_MAX:]
        toasted = not self.shown and self.toasts and (not self.dnd or note.urgency == CRITICAL)
        if self.shown:
            self.render()
        if toasted:
            self.toasts.show(note, replaced)
        elif note.transient:  # shown nowhere and kept nowhere (the center open, or DND): gone
            self.server.closed(note.id, DISMISSED)

    def post(self, app: str, summary: str, body: str, icon: str = "", urgency: int = NORMAL,
             key: str | None = None) -> bool:
        """A notification from a panel in this process, by the bus path's rules but without
        the bus: notify-send from the host's own loop would wait on the host. A key replaces
        an earlier one sharing it, and is the x-canonical-private-synchronous key, so a
        notify-send with that hint (the VPN daemon's) and the panel's replace each other.
        False if the server isn't up yet."""
        if self.server is None:
            return False
        sync = f"x-canonical-private-synchronous:{key}" if key else None
        note_id = self.server.sync.get(sync) if sync else None
        replaced = note_id in self.server.live
        if not replaced:
            note_id = self.server.take_id()
        if sync:
            self.server.sync[sync] = note_id
        self.server.live.add(note_id)
        self.notify(Note(id=note_id, app=app, app_id=app, icon=icon, summary=summary, body=body,
                         actions=[], default=False, urgency=urgency,
                         timeout=DEFAULT_TIMEOUT.get(urgency, 6000), transient=False, resident=False,
                         image=None, code=None), replaced)
        return True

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
        """The history (or one app's) emptied in one go: one render, not one per note."""
        gone = [n for n in self.history if app_id is None or (n.app_id or n.app) == app_id]
        if not gone:
            return
        ids = {n.id for n in gone}
        self.history = [n for n in self.history if n.id not in ids]
        for note in gone:
            if self.toasts:
                self.toasts.remove(note.id)
            self.server.closed(note.id, DISMISSED)
        if self.shown:
            self.render()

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
