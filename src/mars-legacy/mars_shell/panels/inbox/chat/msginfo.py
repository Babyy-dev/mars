"""Message info: who got one of your messages and when, in a card beside its bubble.

    One person:                     A group:
      Read        Today 14:02         READ BY
      Delivered   Today 14:01           Alice            14:02
                                        Frank        Yesterday 22:10
                                      DELIVERED TO
                                        Olivia           14:01

It comes from the daemon's MessageInfo (each person's own receipts, kept as they come), so
it knows only what came since the daemon started keeping them."""

import time

from gi.repository import Gtk

from mars_shell.shared import menu
from mars_shell.shared.rows import box, label

from ..look import days_ago


def moment(t: int) -> str:
    """A receipt's time: the time today, else the day with it."""
    clock = time.strftime("%H:%M", time.localtime(t))
    days = days_ago(t)
    if days <= 0:
        return f"Today {clock}"
    if days == 1:
        return f"Yesterday {clock}"
    if days < 7:
        return time.strftime("%a ", time.localtime(t)) + clock
    return time.strftime("%-d %b ", time.localtime(t)) + clock


def line(name: str, at: int, *classes) -> Gtk.Box:
    row = box(False, "info-row", *classes)
    row.append(label(name, "name", xalign=0, hexpand=True))
    row.append(label(moment(at) if at else "—", "when", "num", xalign=1))
    return row


def card(rows: list, group: bool, voice: bool) -> Gtk.Box:
    """rows: (id, name, delivered, read, played), as MessageInfo gives them."""
    column = box(True, "msginfo")
    if not rows:
        column.append(label("Not delivered yet", "sub", xalign=0))
        return column
    if not group:
        _id, _name, delivered, read, played = rows[0]
        if voice:
            column.append(line("Played", played))
        column.append(line("Read", read))
        column.append(line("Delivered", delivered))
        return column
    sections = [("Played by", [(r[1], r[4]) for r in rows if r[4]])] if voice else []
    sections += [
        ("Read by", [(r[1], r[3]) for r in rows if r[3] and not (voice and r[4])]),
        ("Delivered to", [(r[1], r[2]) for r in rows if r[2] and not r[3]]),
    ]
    for title, people in sections:
        if not people:
            continue
        column.append(label(title, "heading", "menu-heading"))  # (a menu's heading: it's in one)
        for name, at in sorted(people, key=lambda p: -p[1]):
            column.append(line(name, at))
    return column


def show(anchor: Gtk.Widget, rows: list, group: bool, voice: bool, held: Gtk.Widget | None = None,
         position=Gtk.PositionType.LEFT) -> Gtk.Popover | None:
    """The card beside `anchor` (a message, or the Status viewer's "Seen by"), as a menu is
    (a menu all head), gone once you look away."""
    return menu.popup(anchor, [], 0, 0, head=lambda _close: card(rows, group, voice), position=position,
               held=held, size=(anchor.get_width(), anchor.get_height()))
