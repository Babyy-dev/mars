"""The bar's workspaces: a label per workspace, and one pill under the active one that
slides to the next (its front edge leads, its back edge follows: it stretches as it goes
and gathers when it arrives), while the active slot widens and the one it left narrows.
The text flips color exactly where the pill is (drawn twice, the second time clipped to
the pill), so a label the pill is passing over turns as it passes."""

from gi.repository import Gdk, Graphene, Gsk, Gtk

from mars_shell.shared.motion import Ticker
from mars_shell.shared.spring import GLIDE, LEAD, TRACK, TRAIL, Spring
from mars_shell.shared.tokens import HOVER_BARE, PILL, TERTIARY_ALPHA

PAD = 1          # px each side of a label
MIN_SLOT = 9     # px: a slot is never narrower (a one-digit label)
ACTIVE_EXTRA = 46  # px the active slot widens by (its pill: 24 px of air each side)
MARGIN = 5       # px around each slot (the pill's height is the bar's less two of these)


class Slot:
    def __init__(self, ws_id: int, layout):
        self.id = ws_id
        self.layout = layout
        self.empty = False
        self.wide = Spring.feel(GLIDE, 0.0)  # 0 a plain slot .. 1 the active one's width

    def width(self, wide: float) -> float:
        return max(MIN_SLOT, self.layout.get_pixel_size()[0] + 2 * PAD) + ACTIVE_EXTRA * wide


class Workspaces(Gtk.Widget):
    """set(workspaces, active) with [(id, label, empty)]; on_pick(id) on a click."""

    __gtype_name__ = "MarsBarWorkspaces"

    def __init__(self, on_pick, bg_color):
        super().__init__(css_classes=["workspaces"])
        self.on_pick = on_pick
        self.bg_color = bg_color  # () -> Gdk.RGBA: the pill's text
        self.slots: list[Slot] = []
        self.active = None
        self.hover = None
        self.left = Spring.feel(TRAIL, 0.0)
        self.right = Spring.feel(LEAD, 0.0)
        self.placed = False  # the pill has been put somewhere (the first set() jumps)
        self.following = None  # (workspace id, 0..1): a swipe toward it is under way (follow())
        self.width_seen = None  # the width the strip was last centred in (do_size_allocate)
        self.ticker = Ticker(self, self.step)
        click = Gtk.GestureClick()
        click.connect("released", self.on_click)
        self.add_controller(click)
        motion = Gtk.EventControllerMotion()
        motion.connect("motion", lambda _c, x, _y: self.set_hover(self.slot_at(x)))
        motion.connect("leave", lambda _c: self.set_hover(None))
        self.add_controller(motion)
        self.set_cursor(Gdk.Cursor.new_from_name("pointer"))

    # ── what it shows ──

    def set(self, workspaces: list[tuple[int, str, bool]], active: int | None) -> None:
        old = {s.id: s for s in self.slots}
        slots = []
        for ws_id, label, empty in workspaces:
            slot = old.get(ws_id)
            if slot is None or slot.layout.get_text() != label:
                fresh = Slot(ws_id, self.create_pango_layout(label))
                if slot is not None:
                    fresh.wide = slot.wide
                slot = fresh
            slot.empty = empty
            slots.append(slot)
        resized = [s.id for s in slots] != [s.id for s in self.slots]
        self.slots = slots
        moved = active != self.active
        self.active = active
        if moved:
            self.following = None  # the swipe ended on a workspace: go there from where it is
        if self.following:  # mid-swipe (Hyprland made the workspace it's swiping to, say)
            if resized:
                self.queue_resize()
            self.follow(*self.following)
            return
        for slot in slots:
            slot.wide.set_feel(GLIDE)
            slot.wide.target = 1.0 if slot.id == active else 0.0
            if not self.placed:
                slot.wide.jump(slot.wide.target)
        if resized:
            self.queue_resize()
        if moved or resized or not self.placed:
            self.aim(jump=not self.placed or not self.get_mapped())
        self.queue_draw()

    def aim(self, jump: bool) -> None:
        """Point the pill's edges at where the active slot will end up."""
        target = self.rect_of(self.active, settled=True)
        if target is None:
            return
        x0, x1 = target
        if jump:
            self.left.jump(x0)
            self.right.jump(x1)
            self.placed = True
            return
        going_right = x0 > self.left.value
        # the edge in front leads, the one behind trails
        (self.right if going_right else self.left).set_feel(LEAD)
        (self.left if going_right else self.right).set_feel(TRAIL)
        self.left.target, self.right.target = x0, x1
        self.ticker.run()

    def follow(self, toward, amount: float) -> None:
        """A swipe is under way toward workspace `toward`, `amount` (0..1) of the way: the
        pill and the two slots' widths follow it closely (TRACK), between the two places."""
        if self.active is None or not self.placed or toward not in {s.id for s in self.slots}:
            toward, amount = self.active, 0.0
        self.following = (toward, amount)
        for s in self.slots:
            s.wide.set_feel(TRACK)
            s.wide.target = (1 - amount if s.id == self.active else 0.0) + (amount if s.id == toward else 0.0)
        here, there = self.rect_of(self.active, settled=True), self.rect_of(toward, settled=True)
        if here is None or there is None:
            return
        # the pill keeps an active slot's width and slides between the two centres (lerping
        # its edges would pinch it to half width midway, both slots being half wide then)
        by_id = {s.id: s for s in self.slots}
        width = by_id[self.active].width(1.0) * (1 - amount) + by_id[toward].width(1.0) * amount
        centre = (here[0] + here[1]) / 2 * (1 - amount) + (there[0] + there[1]) / 2 * amount
        self.left.set_feel(TRACK)
        self.right.set_feel(TRACK)
        self.left.target, self.right.target = centre - width / 2, centre + width / 2
        self.ticker.run()

    def release(self, target) -> None:
        """The swipe ended: on to workspace `target` from where the fingers left the pill
        (None, or one that isn't here yet: back to the active one, until Hyprland's
        report moves it)."""
        self.following = None
        if target in {s.id for s in self.slots}:
            self.active = target
        for s in self.slots:
            s.wide.set_feel(GLIDE)
            s.wide.target = 1.0 if s.id == self.active else 0.0
        self.aim(jump=False)

    def set_hover(self, slot_id) -> None:
        if slot_id != self.hover:
            self.hover = slot_id
            self.queue_draw()

    # ── geometry ──

    def layout_x(self, settled: bool) -> list[tuple[Slot, float, float]]:
        """[(slot, left, right)], at the springs' targets (settled) or where they are now."""
        total = sum(s.width(s.wide.target) + 2 * MARGIN for s in self.slots)
        x = (self.get_width() - total) / 2
        out = []
        for s in self.slots:
            w = s.width(s.wide.target if settled else s.wide.value)
            x += MARGIN
            out.append((s, x, x + w))
            x += w + MARGIN
        return out

    def rect_of(self, ws_id, settled: bool):
        for s, x0, x1 in self.layout_x(settled):
            if s.id == ws_id:
                return x0, x1
        return None

    def slot_at(self, x: float):
        for s, x0, x1 in self.layout_x(settled=False):
            if x0 - MARGIN <= x <= x1 + MARGIN:
                return s.id
        return None

    # ── input ──

    def on_click(self, gesture, _n, x, _y):
        if gesture.get_current_button() != 1:
            return
        ws_id = self.slot_at(x)
        if ws_id is not None and ws_id != self.active:
            self.on_pick(ws_id)

    # ── motion ──

    def step(self, dt: float) -> bool:
        moving = False
        for s in self.slots:
            moving |= s.wide.step(dt)
        moving |= self.left.step(dt) | self.right.step(dt)
        self.queue_draw()
        return moving

    # ── GTK ──

    def do_measure(self, orientation, _for_size):
        if orientation == Gtk.Orientation.HORIZONTAL:
            n = int(sum(s.width(s.wide.target) + 2 * MARGIN for s in self.slots))
            return n, n, -1, -1
        h = max((s.layout.get_pixel_size()[1] for s in self.slots), default=0)
        return h, h, -1, -1

    def do_size_allocate(self, width, height, baseline):
        # The strip is centred in the width it's given, so a new width moves every label by
        # half the change, and the pill has to move with them. When a slot is added or
        # dropped, set() aims the pill before that width arrives, and the pill is already
        # moving, so the re-aim below doesn't run.
        dx = (width - self.width_seen) / 2 if self.width_seen is not None else 0.0
        self.width_seen = width
        if self.placed and dx:
            for edge in (self.left, self.right):
                edge.value += dx
                edge.target += dx
        if self.placed and not self.ticker.running and not self.following:
            self.aim(jump=True)  # the strip was re-centred (the bar's other parts changed)

    def do_css_changed(self, change):
        Gtk.Widget.do_css_changed(self, change)
        for s in self.slots:
            s.layout = self.create_pango_layout(s.layout.get_text())
        self.queue_resize()

    def do_snapshot(self, snap) -> None:
        h = self.get_height()
        fg = self.get_color()
        top, bottom = MARGIN, h - MARGIN
        geometry = self.layout_x(settled=False)

        def pill(x0, x1) -> Gsk.RoundedRect:
            rect = Graphene.Rect().init(x0, top, max(0.0, x1 - x0), bottom - top)
            shape = Gsk.RoundedRect()  # (kept: init_from_rect's result points into it)
            shape.init_from_rect(rect, min(PILL, (bottom - top) / 2))
            return shape

        def labels(color, dim: bool):
            for s, x0, x1 in geometry:
                w, th = s.layout.get_pixel_size()
                c = color.copy()
                if dim and s.empty and s.id != self.active:
                    c.alpha *= TERTIARY_ALPHA  # an empty workspace: quiet
                snap.save()
                snap.translate(Graphene.Point().init((x0 + x1 - w) / 2, (h - th) / 2))
                snap.append_layout(s.layout, c)
                snap.restore()

        if self.hover is not None and self.hover != self.active:
            span = self.rect_of(self.hover, settled=False)
            if span:
                tint = fg.copy()
                tint.alpha = HOVER_BARE
                snap.push_rounded_clip(pill(span[0] - 4, span[1] + 4))
                snap.append_color(tint, Graphene.Rect().init(span[0] - 4, top, span[1] - span[0] + 8, bottom - top))
                snap.pop()

        labels(fg, dim=True)
        if self.active is None or not self.placed:
            return
        shape = pill(self.left.value, self.right.value)
        snap.push_rounded_clip(shape)
        snap.append_color(fg, shape.bounds)
        labels(self.bg_color(), dim=False)
        snap.pop()
