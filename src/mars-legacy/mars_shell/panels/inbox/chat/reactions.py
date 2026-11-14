"""The emoji to answer with: the usual few in a row, and + for any other (the emoji panel).
The one row everywhere: over a message's menu, over the message from its React button, on the
call card; look.py's .reactions is its look."""

from gi.repository import Gtk

from mars_shell.shared.motion import Unfold, pop_in, press
from mars_shell.shared.rows import box

from ..look import GLYPH_PLUS, REACTIONS

HOVER_LIFT = 1.2  # the one the pointer is on grows this much


def reaction_row(on_pick, on_more=None, focusable: bool = True, **kw) -> Gtk.Box:
    """on_pick(emoji) for one of the usual; on_more(): + was pressed (None: no +).
    focusable=False: the arrow keys don't reach them (the call card has no keyboard). Each
    time it shows, they pop in one after another."""
    row = box(False, "reactions", spacing=2, **kw)
    row.connect("map", pop_in)
    for emoji in REACTIONS:
        key = Gtk.Button(label=emoji, css_classes=["plain", "emoji"], focusable=focusable)
        key.connect("clicked", lambda _b, e=emoji: on_pick(e))
        row.append(press(key, lift=HOVER_LIFT))
    if on_more is not None:
        more = Gtk.Button(label=GLYPH_PLUS, css_classes=["plain", "filled", "glyph", "more-emoji"], focusable=focusable,
                          tooltip_text="Any emoji")
        more.connect("clicked", lambda _b: on_more())
        row.append(press(more))
    return row


def pick_emoji(host, then, text: bool = False) -> None:
    """The emoji panel, for one emoji: then(emoji) once it's picked (a reaction; text: one
    for a message, so kaomoji too). The one way every part of the Inbox asks for one."""
    emoji = host.panel("emoji")
    Unfold.finish_going()  # (a menu fading still has the keyboard: the panel's search wouldn't)
    if emoji is not None:
        emoji.ask(then, text=text)
