"""The Now Playing panel: hangs under the bar's media module and grows out of it.

The card is the shared glass with the cover's colours flowing behind it (Backdrop):
the art, title and artist, the lyrics when they're open, the seek bar with the wave on
its played part, the transport and the lyrics toggle, and a tab per player when there's
more than one. An app playing more than its player describes (a browser's other tabs)
gets a tab per extra source too: picking one shows what it is, with nothing to control
(Players.hidden). That pick is the panel's own; the bar stays on a player.

Built once and kept. While closed it holds no player subscriptions, timers, cava or
textures: on_show() starts them, on_hide() lets them go.
"""

import threading
import time

from gi.repository import GLib, Gtk

from mars_shell.panel import Panel
from mars_shell.shared.detach import Detach
from mars_shell.shared.motion import Nudge, press
from mars_shell.shared.tokens import (BODY, CONTROL, FILL, GLIDE_MS, HEADLINE, HOVER_BARE, INNER, PAD, PILL,
                                      QUIET_ALPHA, SELECTED, SHADOW_ART, SHADOW_ART_LOW, SLIDE_MS, STATE_MS)
from mars_shell.shared.window import popover

from .art import ART_PX, cached_art, load_art, luminance
from .bar import bar_state
from .common import GLYPH, ICON_NEXT, ICON_PAUSE, ICON_PLAY, ICON_PREV, clip, fmt_time, log
from .lyrics import display_names
from .lyricsview import LyricsView
from .place import place
from .players import PLAYING, Players, identity
from .seek import Seek, Wave, shades
from .widgets import Backdrop, Marquee

WIDTH = 360
TICK_MS = 250         # seek bar refresh while open and playing
SEEK_DEBOUNCE_MS = 150
SEEK_HOLD = 1.0       # s the bar ignores the player after a seek (it reports the old spot)
SEEK_STEP = 5         # s, ←/→
PAUSED_ART = 0.86     # the cover settles back this small while paused
FRESH = 0.35          # s after opening during which changes show without their motion

CSS = f"""
.backdrop {{ opacity: 0.6; }}
.content  {{ padding: {PAD}px {PAD}px {PAD - 2}px; }}

/* the cover: lifted on a soft shadow while playing, lower when paused (its
   size settles on a spring: motion.Nudge, and the shadow with it) */
.art {{
  border-radius: {INNER}px; background-color: alpha(@fg, {FILL});
  box-shadow: {SHADOW_ART}; transition: box-shadow {GLIDE_MS}ms ease;
}}
.art.paused {{ box-shadow: {SHADOW_ART_LOW}; }}
.track      {{ margin-right: 4px; }}
/* below the header the card's inset is the power panel's 16 px (the art nests in 10) */
.lower      {{ margin: 0 {16 - PAD}px; }}

/* the transport: round glyph buttons (bare; they sink under the finger: motion.press) */
button.ctl {{ border-radius: {PILL}px; min-width: 44px; min-height: 44px; }}
button.ctl:hover    {{ background: alpha(@fg, {HOVER_BARE}); }}
button.ctl:active   {{ background: alpha(@fg, {SELECTED}); }}
button.ctl:disabled label {{ color: alpha(@fg, {QUIET_ALPHA}); }}
button.ctl label    {{ font-size: 24px; }}
button.play         {{ min-width: 56px; min-height: 56px; }}
button.play label   {{ font-size: 36px; }}

/* the lyrics toggle: a quiet glyph, a filled tile while they're showing */
button.toggle {{ border-radius: {CONTROL}px; min-width: 34px; min-height: 30px; }}
button.toggle:hover  {{ background: alpha(@fg, {HOVER_BARE}); }}
button.toggle label  {{ font-size: 18px; color: alpha(@fg, 0.7); transition: color {STATE_MS}ms ease; }}
button.toggle:disabled label {{ color: alpha(@fg, {QUIET_ALPHA}); }}
button.toggle.on       {{ background: @fg; }}
button.toggle.on label {{ color: @bg; }}

.tabs {{ margin-top: 8px; }}

.lyrics {{ margin-top: 10px; }}
/* a line is a plain button; its colour changes as the lines glide past (GLIDE_MS) */
button.lyric {{ padding: 4px 6px; }}
button.lyric label {{ font-size: {HEADLINE}px; font-weight: 700; color: alpha(@fg, 0.28);
                      transition: color {GLIDE_MS}ms ease; }}
button.lyric.past label {{ color: alpha(@fg, 0.42); }}
button.lyric.now label  {{ color: @fg; }}
.lyrics .unsynced {{ font-size: {BODY}px; color: alpha(@fg, 0.8); padding: 0 6px; }}
"""


def hex_of(rgba) -> str:
    return "#%02x%02x%02x" % tuple(round(c * 255) for c in (rgba.red, rgba.green, rgba.blue))


class MediaPanel(Panel):
    name = "media"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.players = None
        self.own_players = False  # no bar in this host: the Players is ours to close
        self.ticker = 0           # the seek bar's refresh, while the track moves
        self.shown_art = None     # artUrl of the cover on screen
        self.art_job = 0
        self.seek_timer = 0
        self.hold_until = 0.0     # monotonic; ignore the player's position until then
        self.tabs_shape = None    # what the tabs were last built for
        self.peek = None          # key of the hidden source shown instead of a player
        self.opened_at = 0.0
        self.dark, self.fg = True, "#ffffff"

    # ── build (once) ──

    def build(self):
        # The cover's colours flow behind the content; the content sets the size (as the
        # overlay's child, the backdrop would size the card).
        self.main = Gtk.Overlay(css_classes=["glass", "main"], overflow=Gtk.Overflow.HIDDEN,
                                width_request=WIDTH)
        self.main.set_child(Gtk.Box())
        self.backdrop = Backdrop()
        self.main.add_overlay(self.backdrop)
        content = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["content"])
        self.main.add_overlay(content)
        self.main.set_measure_overlay(content, True)
        # The card hangs under the bar's media module, growing out of the bar where the
        # module is (place() sets its margin and the origin's x per open). Dragged away,
        # it stays on screen where it's left until closed; its bottom edge stays put, so
        # the lyrics open upward and fold back down.
        self.detach = Detach(self, popover(self, self.main, side="start", origin=(0.5, 0.0)))

        self.stack = Gtk.Stack(transition_type=Gtk.StackTransitionType.CROSSFADE, vhomogeneous=False,
                               interpolate_size=True, transition_duration=SLIDE_MS)
        content.append(self.stack)
        self.stack.add_named(Gtk.Label(label="Nothing playing", css_classes=["empty"]), "empty")
        self.stack.add_named(self.build_player(), "player")

    def build_player(self) -> Gtk.Widget:
        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)

        row = Gtk.Box(spacing=12)
        self.art = Gtk.Overlay(css_classes=["art"], overflow=Gtk.Overflow.HIDDEN,
                               width_request=ART_PX, height_request=ART_PX)
        self.art_empty = Gtk.Label(label=GLYPH, css_classes=["glyph", "vacant"])
        self.art.set_child(self.art_empty)
        self.art_pic = Gtk.Picture(content_fit=Gtk.ContentFit.COVER, can_shrink=True)
        self.art.add_overlay(self.art_pic)
        self.art_motion = Nudge(self.art, valign=Gtk.Align.CENTER)
        text = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, valign=Gtk.Align.CENTER, hexpand=True,
                       css_classes=["track"])
        self.title = Marquee("title")
        self.artist = Marquee("meta")
        text.append(self.title)
        text.append(self.artist)
        row.append(self.art_motion)
        row.append(text)
        box.append(row)

        self.lyrics = LyricsView(self.on_seek)
        box.append(self.lyrics.revealer)  # between the header and the timeline

        self.seek_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, margin_top=2, css_classes=["lower"])
        self.seek = Seek(self.on_scrub)
        self.wave = Wave(self.seek)
        line = Gtk.Overlay(child=self.wave)  # the wave behind, the seek bar sizing it
        line.add_overlay(self.seek)
        line.set_measure_overlay(self.seek, True)
        times = Gtk.Box()
        self.elapsed = Gtk.Label(css_classes=["caption", "num"], xalign=0, hexpand=True)
        self.left = Gtk.Label(css_classes=["caption", "num"], xalign=1)
        times.append(self.elapsed)
        times.append(self.left)
        self.seek_box.append(line)
        self.seek_box.append(times)
        box.append(self.seek_box)

        transport = Gtk.Box(spacing=18)
        self.sinks = []  # the buttons' press() Nudges (what goes in the box)
        self.prev, self.prev_glyph = self.ctl(ICON_PREV, lambda: self.act("previous", self.prev_glyph, -1))
        self.play, self.play_glyph = self.ctl(ICON_PLAY, lambda: self.act("play_pause"))
        self.play.add_css_class("play")
        self.next, self.next_glyph = self.ctl(ICON_NEXT, lambda: self.act("next", self.next_glyph, 1))
        for sink in self.sinks:
            transport.append(sink)
        box.append(Gtk.CenterBox(center_widget=transport, end_widget=self.lyrics.sink, css_classes=["lower"]))

        self.tabs = Gtk.Box(css_classes=["tabs"], spacing=6, halign=Gtk.Align.CENTER, visible=False)
        box.append(self.tabs)
        return box

    def ctl(self, glyph: str, fn) -> tuple[Gtk.Button, Nudge]:
        """A transport button that sinks under the finger; its glyph is a Nudge, to dart
        or pop."""
        nudge = Nudge(Gtk.Label(label=glyph, css_classes=["mono"]))
        button = Gtk.Button(css_classes=["bare", "ctl"], child=nudge, valign=Gtk.Align.CENTER)
        button.connect("clicked", lambda _b: fn())
        self.sinks.append(press(button))
        return button, nudge

    # ── open and close ──

    def on_show(self, args):
        self.opened_at = time.monotonic()
        bg = self.host.theme.color("bg")
        self.dark = luminance(hex_of(bg)) < 0.5
        self.fg = hex_of(self.host.theme.color("fg"))
        self.seek.set_color(self.fg)
        self.wave.colors = shades(self.fg)
        if self.players is None:  # (else reopened before the last close finished: still listening)
            # the bar's Players already follows every player; only the streams are ours to start
            bar = self.host.panels.get("bar")
            self.players = getattr(bar, "players", None)
            self.own_players = self.players is None
            if self.own_players:
                self.players = Players()
            self.players.add_listener(self.refresh)
            self.players.follow_streams(True)
        left, x = place(bar_state(self.players)["text"], WIDTH)
        self.presence.set_margin_start(left)
        self.presence.origin = (x, 0.0)
        self.refresh()

    def on_hide(self):
        self.detach.dock()  # the next open hangs under the bar again
        self.players.remove_listener(self.refresh)
        self.players.follow_streams(False)
        if self.own_players:
            self.players.close()
        self.players = None
        self.set_ticking(False)
        self.wave.stop()
        self.backdrop.clear()
        self.title.halt()
        self.artist.halt()
        self.lyrics.pause()
        self.seek.reset()
        for nudge in (self.art_motion, self.prev_glyph, self.play_glyph, self.next_glyph, *self.sinks):
            nudge.settle()
        self.art_job += 1  # a cover still loading is dropped
        self.shown_art = None
        self.art_pic.set_paintable(None)
        self.art_empty.set_visible(True)
        if self.seek_timer:
            GLib.source_remove(self.seek_timer)
            self.seek_timer = 0
        self.tabs_shape = None
        self.peek = None

    def fresh(self) -> bool:
        """Just opened: what changes now shows as it is, without its motion."""
        return time.monotonic() - self.opened_at < FRESH

    # ── state → widgets ──

    def refresh(self):
        if self.players is None:  # (a change that came in as it closed)
            return
        player = self.players.current()
        hidden = self.players.hidden()
        peek = next((h for h in hidden if h["key"] == self.peek), None)
        if not player and hidden:  # only hidden sources: show one rather than nothing
            peek = peek or hidden[0]
        self.peek = peek and peek["key"]
        if peek:
            self.show_hidden(peek, player, hidden)
            return
        info = self.players.track(player) if player else None
        if not info or not info["title"]:
            self.stack.set_visible_child_name("empty")
            self.set_ticking(False)
            self.set_art(None)
            return
        self.stack.set_visible_child_name("player")
        title, sub = display_names(info)
        self.title.set_label(title)
        self.title.set_tooltip_text(info["title"] if title != info["title"] else None)
        self.artist.set_label(sub)
        self.artist.set_visible(bool(sub))

        playing = player.props.playback_status == PLAYING
        self.wave.set_active(playing)
        self.backdrop.set_playing(playing)
        (self.art.remove_css_class if playing else self.art.add_css_class)("paused")
        self.art_motion.set_scale(1.0 if playing else PAUSED_ART, animate=not self.fresh())
        glyph = ICON_PAUSE if playing else ICON_PLAY
        label = self.play_glyph.child
        if label.get_label() != glyph:
            label.set_label(glyph)
            if not self.fresh():
                self.play_glyph.pop()
        self.play.set_sensitive(player.props.can_play or player.props.can_pause)
        self.prev.set_sensitive(player.props.can_go_previous)
        self.next.set_sensitive(player.props.can_go_next)

        length = info["length"]
        self.seek_box.set_visible(length > 0)
        if length > 0:
            self.seek.set_range(length)
            self.seek.set_sensitive(player.props.can_seek)
        self.tick()
        self.set_ticking(playing and self.seek_box.get_visible())

        self.refresh_tabs(player.props.player_instance, hidden)
        if info["art"] != self.shown_art:
            self.set_art(info["art"])
        self.lyrics.load(info, self.tick)

    def show_hidden(self, src: dict, player, hidden: list):
        """A source its app plays without describing it: its name and the app's, and
        the transport greyed out, as nothing outside the app can reach it."""
        self.stack.set_visible_child_name("player")
        self.title.set_label(src["title"] or src["app"])
        self.title.set_tooltip_text(None)
        self.artist.set_label(src["app"])
        self.artist.set_visible(True)
        self.wave.set_active(False)
        self.backdrop.set_playing(True)
        self.art.remove_css_class("paused")
        self.art_motion.set_scale(1.0, animate=not self.fresh())
        self.play_glyph.child.set_label(ICON_PAUSE)
        for button in (self.prev, self.play, self.next):
            button.set_sensitive(False)
        self.seek_box.set_visible(False)
        self.set_ticking(False)
        self.lyrics.clear()
        self.refresh_tabs(src["key"], hidden)
        if self.shown_art is not None:
            self.set_art(None)

    def refresh_tabs(self, active: str, hidden: list):
        """A tab per player with something to show, each followed by the sources its
        app plays beyond it; active is the key of the one on show."""
        players = self.players.shown()
        instances = {p.props.player_instance for p in players}
        tabs = []  # (key, app name, what's on)
        for p in players:
            instance = p.props.player_instance
            tabs.append((instance, identity(p), display_names(self.players.track(p))[0]))
            tabs += [(h["key"], h["app"], h["title"]) for h in hidden if h["owner"] == instance]
        tabs += [(h["key"], h["app"], h["title"]) for h in hidden if h["owner"] not in instances]
        shape = [(key, app, on, key == active) for key, app, on in tabs]
        if shape == self.tabs_shape:  # nothing to redo
            return
        self.tabs_shape = shape
        while child := self.tabs.get_first_child():
            self.tabs.remove(child)
        self.tabs.set_visible(len(tabs) > 1)
        if len(tabs) < 2:
            return
        apps = [app for _key, app, _on in tabs]
        for key, app, on in tabs:
            # two Chromium windows, or a browser's tabs: tell them apart by what's on
            name = clip(on, 18) if apps.count(app) > 1 and on else app
            pill = Gtk.Button(css_classes=["pill"] + (["active"] if key == active else []), label=name)
            pill.connect("clicked", lambda _b, k=key: self.pick(k))
            self.tabs.append(pill)

    def pick(self, key: str):
        if not self.players:
            return
        if key.startswith("stream:"):
            self.peek = key
        else:
            self.peek = None
            self.players.choose(key, notify=False)
        self.refresh()

    def set_ticking(self, on: bool):
        """The seek bar follows the track every TICK_MS only while it moves: paused,
        nothing on screen changes by itself (a play, pause or seek comes as a signal)."""
        if on and not self.ticker:
            self.ticker = GLib.timeout_add(TICK_MS, self.on_tick)
        elif not on and self.ticker:
            GLib.source_remove(self.ticker)
            self.ticker = 0

    def on_tick(self):
        self.tick()
        return GLib.SOURCE_CONTINUE

    def tick(self):
        player = self.players.current() if self.players else None
        if not player or not self.seek_box.get_visible():
            return
        if self.seek.held or time.monotonic() < self.hold_until:  # just sought: follow the bar, not the player
            self.lyrics.follow(self.seek.get_value())
            return
        pos = self.players.position(player)
        if pos is None:  # the player doesn't report a position
            self.seek_box.set_visible(False)
            return
        self.seek.set_value(pos)
        self.show_times(pos)
        self.lyrics.follow(pos, player.props.playback_status == PLAYING)

    def show_times(self, pos: float):
        """Elapsed on the left, what's left on the right."""
        self.elapsed.set_label(fmt_time(pos))
        self.left.set_label("-" + fmt_time(max(0.0, self.seek.get_upper() - pos)))

    # ── the cover ──

    def set_art(self, url):
        self.shown_art = url
        self.art_job += 1
        job = self.art_job
        if not url:
            self.show_art(job, None)
            return
        scale = self.win.get_scale_factor()
        dark = self.dark
        ready = cached_art(url, dark, scale)
        if ready:  # the same cover as a moment ago (reopened on the same track)
            self.show_art(job, ready)
            return
        threading.Thread(target=lambda: GLib.idle_add(self.show_art, job, load_art(url, dark, scale)),
                         daemon=True).start()

    def show_art(self, job, result):
        if job != self.art_job:
            return GLib.SOURCE_REMOVE  # a newer track already, or the panel closed
        art, backdrop, accent = result or (None, None, None)
        self.art_pic.set_paintable(art)
        self.art_empty.set_visible(art is None)
        self.backdrop.set_cover(backdrop, fade=not self.fresh())
        self.wave.colors = shades(accent or self.fg)
        self.seek.set_color(accent or self.fg)
        return GLib.SOURCE_REMOVE

    # ── what you do ──

    def act(self, method: str, glyph: Nudge | None = None, direction: int = 0):
        if self.peek:  # a hidden source: nothing to act on
            return
        if glyph:  # the skip arrow darts the way it points
            glyph.dart(direction)
        player = self.players.current() if self.players else None
        if player:
            try:
                getattr(player, method)()
            except GLib.Error as e:
                log(f"{method}: {e.message}")

    def on_seek(self, value: float):
        """A jump from the keys or a lyric line: the player follows shortly, once they settle."""
        self.seek.set_value(value)
        self.hold_until = time.monotonic() + SEEK_HOLD
        self.show_times(value)
        if self.seek_timer:
            GLib.source_remove(self.seek_timer)
        self.seek_timer = GLib.timeout_add(SEEK_DEBOUNCE_MS, self.commit_seek, value)

    def on_scrub(self, value: float, done: bool):
        """The seek bar, dragged: the times and lyrics follow the dot, and the player
        seeks once it's let go."""
        if self.seek_timer:
            GLib.source_remove(self.seek_timer)
            self.seek_timer = 0
        self.show_times(value)
        self.lyrics.follow(value)
        if done:
            self.commit_seek(value)

    def commit_seek(self, value):
        self.seek_timer = 0
        player = self.players.current() if self.players else None
        if player:
            try:
                player.set_position(int(value * 1e6))
                self.players.seeked(player, value)
            except GLib.Error as e:
                log(f"seek: {e.message}")
        self.hold_until = time.monotonic() + SEEK_HOLD
        return GLib.SOURCE_REMOVE

    def on_key(self, name, state) -> bool:
        if name == "space":
            self.act("play_pause")
        elif name in ("l", "L"):
            self.lyrics.toggle()
        elif name in ("bracketleft", "bracketright"):
            self.lyrics.nudge(1 if name == "bracketright" else -1)
        elif name in ("Left", "Right") and self.seek_box.get_visible() and self.seek.get_sensitive():
            target = self.seek.get_value() + (SEEK_STEP if name == "Right" else -SEEK_STEP)
            self.on_seek(max(0, min(target, self.seek.get_upper())))
        else:
            return False
        return True
