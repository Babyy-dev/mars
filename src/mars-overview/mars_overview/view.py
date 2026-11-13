"""The overview: every workspace as a card in a grid. It opens by zooming out of the
current workspace and closes by zooming into the one you pick, so the cards line up with
the real screen at both ends.

Drawn by hand (one widget, GSK nodes): each card is the wallpaper plus every window's
capture at its real position, scaled down.
"""

import math

from gi.repository import Gdk, Graphene, Gsk, Gtk, Pango

from .config import CLOSE_MS, OPEN_MS
from .theme import alpha

PAD = 64          # around the grid
GAP = 40          # between cards
LABEL_H = 40      # the workspace label under each card
RADIUS = 14       # card corners
DRAG_START = 8    # px a press moves before it becomes a drag
BACKDROP_SCALE = 0.25  # the blurred backdrop is rendered this small (blur hides it), once
BACKDROP_BLUR = 10     # px at that scale
FOLLOW_RATE = 25.0     # 1/s: how fast the zoom catches up with the fingers (63% in 40ms)
SHADOW = Gdk.RGBA()
SHADOW.parse("rgba(0, 0, 0, 0.45)")


def rect(x, y, w, h) -> Graphene.Rect:
    return Graphene.Rect().init(x, y, w, h)


def rounded_rect(x, y, w, h, r) -> Gsk.RoundedRect:
    rr = Gsk.RoundedRect()
    rr.init_from_rect(rect(x, y, w, h), max(0, min(r, w / 2, h / 2)))
    return rr


def outline(s, x, y, w, h, r, width, color):
    """A border inside the rect (a native border node: cheaper than stroking a path)."""
    s.append_border(rounded_rect(x, y, w, h, r), [width] * 4, [color] * 4)


def ease_out(t):     # opening: fast start, soft landing (like Hyprland's easeOutQuint)
    return 1 - (1 - t) ** 4


def ease_in_out(t):  # closing: picks up, then settles exactly on the screen
    return 4 * t ** 3 if t < 0.5 else 1 - (-2 * t + 2) ** 3 / 2


def inside(x, y, r) -> bool:
    return r[0] <= x <= r[0] + r[2] and r[1] <= y <= r[1] + r[3]


class Overview(Gtk.Widget):
    def __init__(self, model, wall, shot, textures, colors, rounding, on_choose, on_move, on_close,
                 on_opened=None):
        super().__init__()
        self.model = model
        self.wall = wall
        # The screen as it was: the current workspace's card shows this (exact at the start of
        # the zoom: bar, borders, shadows) until a window is dragged out of it.
        self.shot = shot
        self.composed = shot is None
        self.textures = textures      # address -> Gdk.Texture (None: capture failed)
        self.c = colors
        self.layouts = {}  # see text_layout
        self.rounding = rounding      # Hyprland's window corner radius, logical px
        self.on_choose = on_choose    # (workspace id, window address | None)
        self.on_move = on_move        # (window, workspace id): dropped on another card
        self.on_close = on_close      # the closing zoom finished
        self.on_opened = on_opened    # the opening zoom finished
        self.live = set()             # windows with a picture from this overview (not last time's)
        self.set_focusable(True)

        self.p = 0.0                  # 0: zoomed into self.zoom_ws (= the screen), 1: the grid
        self.zoom_ws = model.active
        self.anim = None              # (start µs, duration ms, from p, to p, easing, done)
        self.hover = None             # workspace id under the pointer
        self.hover_win = None         # window address under the pointer
        self.sel = None               # keyboard selection (workspace id); None until a key moves it
        self.press = None             # (x, y, workspace id, window) of a press
        self.drag = None              # dict while a window is being dragged
        self.pointer = (0.0, 0.0)
        self.closing = False
        self._layout = None
        self.backdrop = None          # the current workspace, blurred: rendered once, see make_backdrop

        motion = Gtk.EventControllerMotion()
        motion.connect("motion", self.on_motion)
        motion.connect("leave", lambda *_: self.set_hover(None, None))
        self.add_controller(motion)
        drag = Gtk.GestureDrag(button=Gdk.BUTTON_PRIMARY)
        drag.connect("drag-begin", self.on_press)
        drag.connect("drag-update", self.on_drag_update)
        drag.connect("drag-end", self.on_release)
        self.add_controller(drag)
        right = Gtk.GestureClick(button=Gdk.BUTTON_SECONDARY)
        right.connect("released", lambda *_: self.cancel())
        self.add_controller(right)
        keys = Gtk.EventControllerKey()
        keys.connect("key-pressed", self.on_key)
        self.add_controller(keys)
        self.ticking = False
        self.painted = False
        self.follow = None            # while fingers drive it: the p they're at (see track)
        self.last_frame = None
        self._dscale = 1.0
        # While the grid is still, the background and each other card are cached render nodes:
        # a live frame redraws only its own card (see do_snapshot). _static_gen invalidates
        # them all; _card_gen[ws id] one card, when a picture on it changes.
        self._static_bg = None
        self._static_cards = {}       # ws id -> (its _card_gen, node)
        self._static_key = None
        self._static_gen = 0
        self._card_gen = {}
        self._owner = None            # window address -> ws id, for the current model

    def release(self):
        """Let go of everything once closed. The input handlers are this widget's own methods,
        a cycle through GTK that Python's GC can't see, so the widget (and every picture it
        holds) would otherwise live on: ~90MB per overview."""
        controllers = self.observe_controllers()
        for c in [controllers.get_item(i) for i in range(controllers.get_n_items())]:
            self.remove_controller(c)
        self.textures = {}
        self.shot = self.wall = self.backdrop = self._static_bg = None
        self._static_cards = {}
        self.anim = self.drag = self.press = None
        self.on_choose = self.on_move = self.on_close = self.on_opened = None

    # ---- model ------------------------------------------------------------

    def set_model(self, model):
        self.model = model
        self.composed = True  # windows moved: the screenshot is out of date
        self._layout = None
        self._static_gen += 1
        self._owner = None
        if self.sel is not None and not model.workspace(self.sel):
            self.sel = model.active
        self.queue_draw()

    def add_textures(self, textures, live=False):
        textures = {a: t for a, t in textures.items() if t}
        self.textures.update(textures)
        if live:
            self.live.update(textures)
        if self._owner is None:
            self._owner = {w.address: ws.id for ws in self.model.workspaces for w in ws.windows}
        for a in textures:  # a picture on another card changed: redraw that card's cache
            ws_id = self._owner.get(a)
            if ws_id is not None and ws_id != self.model.active:
                self._card_gen[ws_id] = self._card_gen.get(ws_id, 0) + 1
        self.queue_draw()

    # ---- layout -----------------------------------------------------------

    def layout(self) -> tuple[dict[int, tuple], int]:
        """Card rects (in the widget, grid zoom) by workspace id, and the column count."""
        W, H = self.get_width(), self.get_height()
        if self._layout and self._layout[0] == (W, H):
            return self._layout[1], self._layout[2]
        spaces = self.model.workspaces
        n = len(spaces)
        aspect = self.model.width / self.model.height
        best = None
        for cols in range(1, n + 1):
            rows = math.ceil(n / cols)
            tw = min((W - 2 * PAD - (cols - 1) * GAP) / cols,
                     (H - 2 * PAD - rows * LABEL_H - (rows - 1) * GAP) / rows * aspect)
            if best is None or tw > best[0] + 0.5:
                best = (tw, cols, rows)
        tw, cols, rows = best
        th = tw / aspect
        y0 = (H - (rows * (th + LABEL_H) + (rows - 1) * GAP)) / 2
        rects = {}
        for i, ws in enumerate(spaces):
            r, c = divmod(i, cols)
            in_row = min(cols, n - r * cols)  # the last row is centered too
            x0 = (W - (in_row * tw + (in_row - 1) * GAP)) / 2
            rects[ws.id] = (x0 + c * (tw + GAP), y0 + r * (th + LABEL_H + GAP), tw, th)
        self._layout = ((W, H), rects, cols)
        return rects, cols

    def camera(self, e):
        """(scale, dx, dy) that puts the zoom card over the whole screen at e=0, the grid at e=1."""
        rects, _ = self.layout()
        R = rects.get(self.zoom_ws)
        if not R:
            return 1.0, 0.0, 0.0
        W, H = self.get_width(), self.get_height()
        cx, cy = R[0] * e, R[1] * e                       # lerp from (0, 0, W, H) to R
        cw = W + (R[2] - W) * e
        k = cw / R[2]
        return k, cx - R[0] * k, cy - R[1] * k

    def window_rects(self, ws, card):
        x, y, w, _h = card
        f = w / self.model.width
        for win in ws.windows:
            yield win, (x + win.x * f, y + win.y * f, win.w * f, win.h * f)

    def hit(self, x, y):
        """(workspace id, window) at a widget point, grid zoom."""
        rects, _ = self.layout()
        for ws in self.model.workspaces:
            card = rects[ws.id]
            if inside(x, y, card) or inside(x, y, (card[0], card[1] + card[3], card[2], LABEL_H)):
                win = None
                for w, r in self.window_rects(ws, card):
                    if inside(x, y, r):
                        win = w  # last match: windows are bottom to top
                return ws.id, win
        return None, None

    # ---- animation --------------------------------------------------------

    def animate(self, to, ms, easing, done=None):
        self.follow = None
        self.anim = (None, ms, self.p, to, easing, done)
        if not self.ticking:  # the frame clock runs only while something moves
            self.ticking = True
            self.add_tick_callback(self.on_tick)
        self.queue_draw()

    def open(self):
        self.animate(1.0, OPEN_MS, ease_out, lambda: self.on_opened and self.on_opened())

    def track(self, p):
        """Follow the fingers to p. Not directly: the overview appears ~0.1s into a swipe, by
        when the fingers are already a way in, and jumping there shows as a jolt. It eases
        after them instead (most of the way in ~40ms). Past the grid it gives a little."""
        if self.closing:
            return
        self.anim = None
        if p > 1:
            p = 1 + (p - 1) * 0.25
        self.follow = max(0.0, min(1.12, p))
        if not self.ticking:
            self.ticking = True
            self.last_frame = None
            self.add_tick_callback(self.on_tick)

    def settle(self, opened_before: bool):
        """Fingers off, staying open: finish the zoom out from wherever it is."""
        done = None if opened_before else (lambda: self.on_opened and self.on_opened())
        self.animate(1.0, max(120, OPEN_MS * min(1.0, abs(1 - self.p) * 1.5)), ease_out, done)

    def close_to(self, ws_id, ms=CLOSE_MS, easing=ease_in_out):
        """Zoom into ws_id, then on_close. The caller switches workspace first."""
        if self.closing:
            return
        self.closing = True
        self.drag = self.press = None
        # Picking another workspace only happens from the grid (p=1), where every target
        # gives the same picture, so retargeting the camera there doesn't jump.
        self.zoom_ws = ws_id
        self.animate(0.0, ms, easing, self.on_close)

    def cancel(self, released=False):
        """Close, back into the current workspace. released: fingers just let go mid-zoom,
        so carry on from there at that pace instead of a fresh, slow-starting zoom."""
        if released:
            self.close_to(self.model.active, max(120, CLOSE_MS * min(1.0, self.p * 1.5)), ease_out)
        else:
            self.close_to(self.model.active)

    def on_tick(self, _widget, clock):
        if self.follow is not None:
            now = clock.get_frame_time()
            if not self.painted:  # the first frame is the screen itself, exactly
                self.queue_draw()
                return True
            dt = 0.0 if self.last_frame is None else min(0.05, (now - self.last_frame) / 1e6)
            self.last_frame = now
            self.p += (self.follow - self.p) * (1 - math.exp(-dt * FOLLOW_RATE))
            self.queue_draw()
            return True
        if not self.anim:
            self.ticking = False
            return False
        start, ms, a, b, easing, done = self.anim
        now = clock.get_frame_time()
        if start is None:
            if not self.painted:
                # The first frame uploads every picture to the GPU (slow, ~80ms) while the card
                # still sits exactly on the screen; the clock starts after it, so no frame skips.
                self.queue_draw()
                return True
            start = now
            self.anim = (start, ms, a, b, easing, done)
        t = min(1.0, (now - start) / 1000 / ms)
        self.p = a + (b - a) * easing(t)
        self.queue_draw()
        if t < 1.0:
            return True
        self.anim = None
        self.ticking = False  # off before done(): it may start another animation
        if done:
            done()
        return False

    # ---- input ------------------------------------------------------------

    def interactive(self) -> bool:
        return not self.closing and self.p >= 0.999 and self.anim is None and self.follow is None

    def set_hover(self, ws_id, address):
        if (ws_id, address) != (self.hover, self.hover_win):
            self.hover, self.hover_win = ws_id, address
            self.queue_draw()

    def on_motion(self, _ctl, x, y):
        if self.press:
            return  # a press or drag is in progress: the drag gesture tracks the pointer
        self.pointer = (x, y)
        if not self.interactive():
            return
        ws_id, win = self.hit(x, y)
        self.set_hover(ws_id, win.address if win else None)
        if ws_id is not None:
            self.sel = None  # the mouse took over

    def on_press(self, _g, x, y):
        if not self.interactive():
            return
        ws_id, win = self.hit(x, y)
        self.press = (x, y, ws_id, win)

    def on_drag_update(self, _g, dx, dy):
        if not self.press:
            return
        x0, y0, ws_id, win = self.press
        self.pointer = (x0 + dx, y0 + dy)
        if self.drag is None and win and math.hypot(dx, dy) > DRAG_START:
            rects, _ = self.layout()
            r = next(r for w, r in self.window_rects(self.model.workspace(ws_id), rects[ws_id]) if w is win)
            self.drag = {"win": win, "from": ws_id, "grab": (x0 - r[0], y0 - r[1]), "size": (r[2], r[3])}
            if ws_id == self.model.active:
                self.composed = True  # the screenshot can't leave the dragged window out
        if self.drag:
            target, _ = self.hit(*self.pointer)
            self.set_hover(target, None)
            self.queue_draw()

    def on_release(self, _g, dx, dy):
        press, drag = self.press, self.drag
        self.press = self.drag = None
        if not press:
            return
        x0, y0, ws_id, win = press
        if drag:
            target, _ = self.hit(x0 + dx, y0 + dy)
            if target is not None and target != drag["from"]:
                # Show it in the new card right away; on_move re-reads Hyprland for its real place.
                self.model.workspace(drag["from"]).windows.remove(drag["win"])
                self.model.workspace(target).windows.append(drag["win"])
                self.on_move(drag["win"], target)
            self.queue_draw()
            return
        if ws_id is None:
            self.cancel()  # a click on the empty background
        else:
            self.choose(ws_id, win)

    def choose(self, ws_id, win=None):
        if self.closing:
            return
        self.on_choose(ws_id, win.address if win else None)
        self.close_to(ws_id)

    def on_key(self, _ctl, keyval, _code, state):
        name = Gdk.keyval_name(keyval) or ""
        if name == "Escape":
            self.cancel()
            return True
        if not self.interactive():
            return True
        spaces = self.model.workspaces
        ids = [ws.id for ws in spaces]
        cur = self.sel if self.sel in ids else (self.hover if self.hover in ids else self.model.active)
        i = ids.index(cur) if cur in ids else 0
        _, cols = self.layout()
        moves = {"Left": -1, "h": -1, "Right": 1, "l": 1, "Up": -cols, "k": -cols, "Down": cols, "j": cols,
                 "Tab": 1, "ISO_Left_Tab": -1}
        if name in moves:
            j = i + moves[name]
            if name in ("Tab", "ISO_Left_Tab"):
                j %= len(ids)
            if 0 <= j < len(ids):
                self.sel = ids[j]
                self.hover, self.hover_win = None, None
                self.queue_draw()
            return True
        if name in ("Return", "KP_Enter", "space"):
            self.choose(cur)
            return True
        ch = Gdk.keyval_to_unicode(keyval)
        if ch:  # a workspace's label, as the bar shows it (1, 2, ...)
            ws = next((w for w in spaces if w.label == chr(ch)), None)
            if ws:
                self.choose(ws.id)
            return True
        return False

    # ---- drawing ----------------------------------------------------------

    def do_snapshot(self, s):
        W, H = self.get_width(), self.get_height()
        if W <= 0 or H <= 0:
            return
        e = self.p
        k, dx, dy = self.camera(e)
        rects, _ = self.layout()
        native = self.get_native()
        surface = native and native.get_surface()
        self._dscale = surface.get_scale() if surface else 1.0
        if self.backdrop is None:
            self.backdrop = self.make_backdrop(W, H) or False
            self.warm_up()
        # The camera is applied to each card's rect, not as a transform on the snapshot: under a
        # scale transform GTK can render a rounded clip's contents offscreen at the unscaled
        # (grid) size and stretch that, which blurred the zoomed-in card to mush.
        cards = [(ws, rects[ws.id]) for ws in self.model.workspaces if ws.id != self.zoom_ws]
        top = [(ws, rects[ws.id]) for ws in self.model.workspaces if ws.id == self.zoom_ws]  # on top

        def place(r):  # a grid rect, through the camera
            return r[0] * k + dx, r[1] * k + dy, r[2] * k, r[3] * k

        if e >= 1 and self.anim is None and self.follow is None and not self.drag:
            # The grid, still: only cards with a new live frame change from frame to frame. The
            # rest are the same nodes as last frame, so GTK neither rebuilds nor repaints them.
            key = (W, H, self.hover, self.hover_win, self.sel, self.zoom_ws, self._static_gen)
            if key != self._static_key:
                self._static_bg, self._static_cards, self._static_key = None, {}, key
            if self._static_bg is None:
                snap = Gtk.Snapshot()
                self.draw_background(snap, W, H)
                self._static_bg = snap.to_node() or False
            if self._static_bg:
                s.append_node(self._static_bg)
            for ws, r in cards:
                gen = self._card_gen.get(ws.id, 0)
                cached = self._static_cards.get(ws.id)
                if not cached or cached[0] != gen:
                    snap = Gtk.Snapshot()
                    self.draw_card(snap, ws, place(r), e, k)
                    cached = self._static_cards[ws.id] = (gen, snap.to_node())
                if cached[1]:
                    s.append_node(cached[1])
        else:
            # Moving: drop the cache. Its nodes hold old live frames, and a window's GPU
            # buffers come back only once nothing holds them (gpu.release), so a kept node
            # would stall that window's capture until the grid stands still again.
            if self._static_key is not None:
                self._static_bg, self._static_cards, self._static_key = None, {}, None
            self.draw_background(s, W, H)
            for ws, r in cards:
                self.draw_card(s, ws, place(r), e, k)
        for ws, r in top:
            self.draw_card(s, ws, place(r), e, k)
        if self.drag:
            self.draw_drag(s)
        self.painted = True

    def draw_background(self, s, W, H):
        """The current workspace, blurred and dimmed. GTK's backdrop-filter re-blurs the screen
        every frame (~40ms here), so the blur is made once (make_backdrop) and reused."""
        if self.backdrop:
            s.append_scaled_texture(self.backdrop, Gsk.ScalingFilter.LINEAR, rect(0, 0, W, H))
        s.append_color(alpha(self.c["bg"], 0.55 if self.backdrop else 0.92), rect(0, 0, W, H))

    def filter(self, tex, w):
        """Plain linear down to half size, mipmaps (trilinear) only below. Trilinear between
        1x and 0.5x blends in the half-size copy, which visibly softens text: most of all at
        the start of a swipe, where the card is nearly the screen."""
        ratio = w * self._dscale / max(1, tex.get_width())
        return Gsk.ScalingFilter.LINEAR if ratio >= 0.5 else Gsk.ScalingFilter.TRILINEAR

    def warm_up(self):
        """Upload every picture (and its mipmaps) now, in one small offscreen render, instead
        of one by one as the cards slide into view during the zoom."""
        native = self.get_native()
        if not native or not native.get_renderer():
            return
        snap = Gtk.Snapshot()
        for tex in [self.wall, self.shot, *self.textures.values()]:
            if tex:
                snap.append_scaled_texture(tex, Gsk.ScalingFilter.TRILINEAR, rect(0, 0, 16, 10))
        node = snap.to_node()
        try:
            if node:
                native.get_renderer().render_texture(node, rect(0, 0, 16, 10))
        except Exception:  # noqa: BLE001 - only an optimisation
            pass

    def make_backdrop(self, W, H):
        ws = self.model.workspace(self.model.active)
        native = self.get_native()
        if not ws or not native or not native.get_renderer():
            return None
        w, h = max(1, round(W * BACKDROP_SCALE)), max(1, round(H * BACKDROP_SCALE))
        # The card drawn past the edges, so the blur doesn't fade them to black.
        m = BACKDROP_BLUR * 2
        cw = w + 2 * m
        ch = cw * self.model.height / self.model.width
        card = (-m, (h - ch) / 2, cw, ch)
        snap = Gtk.Snapshot()
        snap.push_blur(BACKDROP_BLUR)
        snap.push_clip(rect(*card))
        if self.shot:
            snap.append_scaled_texture(self.shot, Gsk.ScalingFilter.TRILINEAR, rect(*card))
        else:
            self.draw_wallpaper(snap, card[0], card[1], cw / self.model.width)
            for win, r in self.window_rects(ws, card):
                if tex := self.textures.get(win.address):
                    snap.append_scaled_texture(tex, Gsk.ScalingFilter.TRILINEAR, rect(*r))
        snap.pop()
        snap.pop()
        node = snap.to_node()
        try:
            return node and native.get_renderer().render_texture(node, rect(0, 0, w, h))
        except Exception:  # noqa: BLE001 - no backdrop is fine: a plain dim instead
            return None

    def draw_card(self, s, ws, card, e, k=1.0):
        """card: its rect on screen; k: the camera's zoom (labels and corners scale with it)."""
        x, y, w, h = card
        f = w / self.model.width
        radius = RADIUS * e * k        # square at e=0, where the card is the screen
        s.push_rounded_clip(rounded_rect(x, y, w, h, radius))
        live = all(win.address in self.live for win in ws.windows)
        top = self.model.reserved[1] * f
        if ws.id == self.model.active and not self.composed and live:
            # Live pictures (a playing video keeps playing). The screenshot only for the bar's
            # strip, fading in as the card becomes the screen: blending the whole screenshot
            # in would double up anything that moved since it was taken.
            self.draw_windows(s, ws, card, f, e)
            if top > 0 and e < 1:
                s.push_clip(rect(x, y, w, top))
                s.push_opacity(1 - e)
                s.append_scaled_texture(self.shot, self.filter(self.shot, w), rect(x, y, w, h))
                s.pop()
                s.pop()
        elif ws.id == self.model.active and not self.composed:
            # Before its live pictures arrive: the screenshot, exact at the start of the zoom
            # (bar, borders, shadows).
            s.append_scaled_texture(self.shot, self.filter(self.shot, w), rect(x, y, w, h))
            if top > 0 and e > 0:
                # The bar belongs on the card while it is the screen, not in the grid (no other
                # card has one): cover its strip with the drawn-up picture as the zoom goes out.
                s.push_clip(rect(x, y, w, top))
                s.push_opacity(e)
                self.draw_windows(s, ws, card, f, e)
                s.pop()
                s.pop()
            for win, r in self.window_rects(ws, card):  # hover marks only; the shot has the pictures
                if e >= 0.999 and win.address == self.hover_win:
                    self.draw_window(s, win, r, f, hovered=True, picture=False)
        else:
            self.draw_windows(s, ws, card, f, e)
        if ws.new:
            s.append_color(alpha(self.c["bg"], 0.55 * e), rect(x, y, w, h))
            self.draw_text(s, "+", x + w / 2, y + h / 2, alpha(self.c["fg"], 0.8 * e), size=28)
        s.pop()

        # Outline: the current workspace solid, hovered / selected / drop target fainter.
        target = self.hover == ws.id and (not self.drag or ws.id != self.drag["from"])
        selected = self.sel == ws.id
        if ws.id == self.model.active:
            outline(s, x, y, w, h, radius, 2.5, alpha(self.c["fg"], e))
        elif target or selected:
            outline(s, x, y, w, h, radius, 2, alpha(self.c["fg"], 0.55 * e))
        else:
            outline(s, x, y, w, h, radius, 1, alpha(self.c["fg"], 0.12 * e))

        # Label under the card, styled like the bar: the current one as a filled pill.
        label = "new" if ws.new else ws.label
        if e <= 0.01:
            return  # labels are invisible at the screen end of the zoom
        lx, ly = x + w / 2, y + h + (LABEL_H / 2 + 2) * k
        size = 13 * k
        if ws.id == self.model.active:
            layout = self.text_layout(label, size)
            tw = max(layout.get_pixel_size()[0] + 30 * k, 44 * k)
            pill = rounded_rect(lx - tw / 2, ly - 11 * k, tw, 22 * k, 11 * k)
            s.push_rounded_clip(pill)
            s.append_color(alpha(self.c["fg"], e), pill.bounds)
            s.pop()
            self.draw_text(s, label, lx, ly, alpha(self.c["bg"], e), size=size)
        else:
            self.draw_text(s, label, lx, ly, alpha(self.c["fg"], (0.9 if target or selected else 0.6) * e), size=size)

    def draw_windows(self, s, ws, card, f, e):
        """The card drawn up from parts: wallpaper, then each window's picture where it sits."""
        self.draw_wallpaper(s, card[0], card[1], f)
        dragged = self.drag["win"] if self.drag else None
        for win, r in self.window_rects(ws, card):
            if win is not dragged:
                self.draw_window(s, win, r, f, hovered=e >= 0.999 and win.address == self.hover_win)

    def draw_wallpaper(self, s, x, y, f):
        mx, my = x, y  # the card is the whole monitor, which the wallpaper covers
        mw, mh = self.model.width * f, self.model.height * f
        if not self.wall:
            s.append_color(self.c["bg_alt"], rect(mx, my, mw, mh))
            return
        tw, th = self.wall.get_width(), self.wall.get_height()
        z = max(mw / tw, mh / th)  # swaybg -m fill: cover, centered
        s.append_scaled_texture(self.wall, self.filter(self.wall, tw * z),
                                rect(mx + (mw - tw * z) / 2, my + (mh - th * z) / 2, tw * z, th * z))

    def draw_window(self, s, win, r, f, hovered=False, picture=True):
        x, y, w, h = r
        rr = rounded_rect(x, y, w, h, self.rounding * f)
        s.push_rounded_clip(rr)
        tex = self.textures.get(win.address)
        if not picture:
            pass
        elif tex:
            s.append_scaled_texture(tex, self.filter(tex, w), rect(x, y, w, h))
        else:  # not captured (yet): a plain card with the app's name
            s.append_color(self.c["bg_alt"], rect(x, y, w, h))
            self.draw_text(s, win.cls, x + w / 2, y + h / 2, alpha(self.c["fg"], 0.7), size=max(8, min(14, w / 12)))
        if hovered:
            s.append_color(alpha(self.c["fg"], 0.10), rect(x, y, w, h))
        s.pop()
        if hovered:
            outline(s, x, y, w, h, self.rounding * f, 1.5, alpha(self.c["fg"], 0.7))

    def draw_drag(self, s):
        d = self.drag
        px, py = self.pointer
        gx, gy = d["grab"]
        w, h = d["size"]
        x, y = px - gx, py - gy
        f = w / d["win"].w
        rr = rounded_rect(x, y, w, h, self.rounding * f)
        s.append_outset_shadow(rr, SHADOW, 0, 8, 0, 24)
        s.push_opacity(0.92)
        self.draw_window(s, d["win"], (x, y, w, h), f)
        s.pop()

    def text_layout(self, text, size) -> Pango.Layout:
        """A layout per (text, half-pixel size), kept: the zoom asks for every label at every
        frame, and making a layout and parsing a font description each time added up to
        8-10 a frame at 120 Hz. Read-only to callers."""
        key = (text, round(size * 2))
        layout = self.layouts.get(key)
        if layout is None:
            if len(self.layouts) >= 256:
                self.layouts.clear()
            layout = self.layouts[key] = self.create_pango_layout(text)
            desc = Pango.FontDescription.from_string("GeistMono Nerd Font Propo")
            desc.set_absolute_size(size * Pango.SCALE)  # px, any size (labels scale with the zoom)
            layout.set_font_description(desc)
        return layout

    def draw_text(self, s, text, cx, cy, color, size=13):
        layout = self.text_layout(text, size)
        tw, th = layout.get_pixel_size()
        s.save()
        s.translate(Graphene.Point().init(cx - tw / 2, cy - th / 2))
        s.append_layout(layout, color)
        s.restore()
