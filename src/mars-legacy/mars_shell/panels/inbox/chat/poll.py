"""PollView: a poll in a conversation. Its question, how many may be chosen, and each option
as a row: a round check, the option, how many chose it, and a bar of that share. A click on
a row chooses it (or takes it back) at once, here, and the daemon then sends it; when the
counts change (someone voted) the bars glide to their new lengths and a check pops in.
Who chose an option shows on its row's tooltip."""

from gi.repository import Gdk, Graphene, Gsk, Gtk, Pango

from mars_shell.shared.motion import GLIDE, SNAP, Spring, Ticker
from mars_shell.shared.rows import box, label


def faded(color: Gdk.RGBA, alpha: float) -> Gdk.RGBA:
    out = color.copy()
    out.alpha = color.alpha * alpha
    return out


def ink_on(color: Gdk.RGBA) -> Gdk.RGBA:
    """Black or white, whichever reads on `color`."""
    light = 0.2126 * color.red + 0.7152 * color.green + 0.0722 * color.blue > 0.6
    out = Gdk.RGBA()
    out.parse("black" if light else "white")
    return out


class Check(Gtk.Widget):
    """A round check: a ring (in the text's color), and once chosen a filled disc (its own
    color: the accent, from CSS) with a tick that pops in."""

    __gtype_name__ = "MarsInboxPollCheck"
    SIDE = 18

    def __init__(self, chosen: bool):
        super().__init__(valign=Gtk.Align.CENTER)
        self.fill = Spring.feel(SNAP, 1.0 if chosen else 0.0)
        self.ticker = Ticker(self, self.on_step)

    def set_chosen(self, chosen: bool, animate: bool = True) -> None:
        target = 1.0 if chosen else 0.0
        if not animate or not self.get_mapped():
            self.fill.jump(target)
            self.queue_draw()
        elif target != self.fill.target:
            self.fill.target = target
            self.ticker.run()

    def on_step(self, dt) -> bool:
        moving = self.fill.step(dt)
        self.queue_draw()
        return moving

    def do_measure(self, _orientation, _for_size):
        return self.SIDE, self.SIDE, -1, -1

    def do_snapshot(self, snap) -> None:
        side = self.SIDE
        fill = self.get_color()
        ring = faded(self.get_parent().get_color(), 0.45)
        whole = Graphene.Rect().init(0.75, 0.75, side - 1.5, side - 1.5)
        shape = Gsk.RoundedRect()
        shape.init_from_rect(whole, (side - 1.5) / 2)
        snap.append_border(shape, [1.5] * 4, [ring] * 4)
        f = max(0.0, self.fill.value)
        if f <= 0.001:
            return
        r = side / 2 * min(1.15, f)
        disc = Gsk.RoundedRect()
        disc.init_from_rect(Graphene.Rect().init(side / 2 - r, side / 2 - r, 2 * r, 2 * r), r)
        snap.push_rounded_clip(disc)
        snap.append_color(fill, Graphene.Rect().init(0, 0, side, side))
        snap.pop()
        # the tick, drawn in as the disc fills
        tick = Gsk.PathBuilder.new()
        points = ((0.28, 0.52), (0.44, 0.67), (0.73, 0.36))
        tick.move_to(points[0][0] * side, points[0][1] * side)
        for x, y in points[1:]:
            tick.line_to(x * side, y * side)
        ink = faded(ink_on(fill), min(1.0, f))
        stroke = Gsk.Stroke.new(2.0)
        stroke.set_line_cap(Gsk.LineCap.ROUND)
        stroke.set_line_join(Gsk.LineJoin.ROUND)
        snap.append_stroke(tick.to_path(), stroke, ink)


class Bar(Gtk.Widget):
    """An option's share of the votes: a thin track (the text's color, faint), filled that
    far in its own color (the accent, from CSS); it glides there."""

    __gtype_name__ = "MarsInboxPollBar"
    LINE = 4

    def __init__(self, share: float):
        super().__init__(hexpand=True)
        self.share = Spring.feel(GLIDE, share)
        self.ticker = Ticker(self, self.on_step)

    def set_share(self, share: float) -> None:
        if not self.get_mapped():
            self.share.jump(share)
            self.queue_draw()
        elif share != self.share.target:
            self.share.target = share
            self.ticker.run()

    def on_step(self, dt) -> bool:
        moving = self.share.step(dt)
        self.queue_draw()
        return moving

    def do_measure(self, orientation, _for_size):
        return (40, 40, -1, -1) if orientation == Gtk.Orientation.HORIZONTAL else (self.LINE, self.LINE, -1, -1)

    def do_snapshot(self, snap) -> None:
        w, h = self.get_width(), self.get_height()
        for share, paint in ((1.0, faded(self.get_parent().get_color(), 0.14)), (self.share.value, self.get_color())):
            if share <= 0.001:
                continue
            rect = Graphene.Rect().init(0, 0, max(h, w * min(1.0, share)), h)
            shape = Gsk.RoundedRect()
            shape.init_from_rect(rect, h / 2)
            snap.push_rounded_clip(shape)
            snap.append_color(paint, rect)
            snap.pop()


def asks(selectable: int, options: int) -> str:
    if selectable == 1:
        return "Choose one"
    if selectable <= 0 or selectable >= options:
        return "Choose one or more"
    return f"Choose up to {selectable}"


class PollView(Gtk.Box):
    """A poll's question and options. on_vote(names) sends a choice (names: all chosen)."""

    def __init__(self, message: dict, chars: int, on_vote=None):
        super().__init__(orientation=Gtk.Orientation.VERTICAL, css_classes=["poll"])
        self.on_vote = on_vote
        self.options: list[str] = list(message.get("options", []))
        self.selectable = int(message.get("selectable", 0))
        self.append(label(message.get("title", ""), "question", xalign=0, wrap=True,
                          wrap_mode=Pango.WrapMode.WORD_CHAR, max_width_chars=chars))
        self.asks = label(asks(self.selectable, len(self.options)), "asks", xalign=0)
        self.append(self.asks)
        self.rows = []
        for i, name in enumerate(self.options):
            row = box(True, "option")
            top = box(False)
            check = Check(False)
            top.append(check)
            top.append(label(name, "name", xalign=0, hexpand=True, wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR,
                             max_width_chars=max(10, chars - 6)))
            count = label("", "tally", "num", valign=Gtk.Align.CENTER)
            top.append(count)
            row.append(top)
            bar = Bar(0.0)
            row.append(bar)
            if on_vote is not None:
                row.set_cursor(Gdk.Cursor.new_from_name("pointer"))
                click = Gtk.GestureClick()
                click.connect("released", lambda *_a, i=i: self.choose(i))
                row.add_controller(click)
            self.append(row)
            self.rows.append((row, check, count, bar))
        # how many voted: the bubble puts it on its last line, beside the time
        self.total = label("", "total", xalign=0, hexpand=True, valign=Gtk.Align.END)
        self.show(message, animate=False)

    def show(self, message: dict, animate: bool = True) -> None:
        """The counts as `message` has them (a vote came)."""
        self.votes = [int(v) for v in message.get("votes", [])] or [0] * len(self.options)
        self.chosen = [bool(c) for c in message.get("chosen", [])] or [False] * len(self.options)
        voters = list(message.get("voters", [])) or [""] * len(self.options)
        most = max(self.votes) if self.votes else 0
        for i, (row, check, count, bar) in enumerate(self.rows):
            n = self.votes[i] if i < len(self.votes) else 0
            count.set_label(str(n) if n else "")
            bar.set_share(n / most if most else 0.0)
            check.set_chosen(i < len(self.chosen) and self.chosen[i], animate)
            row.set_tooltip_text(voters[i] if i < len(voters) and voters[i] else None)
        people = sum(self.votes)
        self.total.set_label("No votes yet" if not people else f"{people} vote{'s' if people != 1 else ''}")

    def choose(self, i: int) -> None:
        """A click on option i: chosen (one-choice polls: instead of the one before), or
        taken back if it was. Shown at once; sent to the daemon."""
        chosen = list(self.chosen)
        if chosen[i]:
            chosen[i] = False
        elif self.selectable == 1:
            chosen = [j == i for j in range(len(chosen))]
        elif self.selectable > 1 and sum(chosen) >= self.selectable:
            self.asks.add_css_class("warn")  # (already as many as may be)
            return
        else:
            chosen[i] = True
        self.asks.remove_css_class("warn")
        votes = [v - (1 if was else 0) + (1 if now else 0) for v, was, now in zip(self.votes, self.chosen, chosen)]
        self.show(dict(votes=votes, chosen=chosen,
                       voters=[row.get_tooltip_text() or "" for row, *_ in self.rows]))
        if self.on_vote is not None:
            self.on_vote([name for name, on in zip(self.options, chosen) if on])



Check.set_css_name("pollcheck")
Bar.set_css_name("pollbar")
