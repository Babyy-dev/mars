"""The panel's lyrics, Apple Music's way: every line, the one being sung bright and kept
a little above the middle, gliding there as the song goes. A click on a line jumps to
it; a right-click says "this is the line being sung now" (as do [ and ], half a second
at a time), and that shift is kept for the song (lyrics.save_offset).

LyricsView owns the lyrics, the revealer they sit in and the toggle button; the panel
places both and tells it where the track is (follow).
"""

import bisect
import json
import threading
import time

from gi.repository import Gdk, GLib, Gtk, Pango

from mars_shell.shared.motion import GLIDE, Spring

from .common import ICON_LYRICS, STATE
from .lyrics import LYRICS_LEAD, find_lyrics, load_offset, lyric_markup, lyrics_key, save_offset
from .sponsorblock import to_song, to_video
from .widgets import FadeEdges

HEIGHT = 200  # px of the expanded lyrics
FADE = 36     # px over which they fade out at its top and bottom
FREE = 3.0    # s auto-scroll waits after you scroll the lyrics yourself
NUDGE = 0.5   # s per [ / ]


def load_state() -> dict:
    try:
        return json.loads(STATE.read_text())
    except (OSError, ValueError):
        return {}


def save_state(**changes):
    state = load_state() | changes
    try:
        STATE.parent.mkdir(parents=True, exist_ok=True)
        STATE.write_text(json.dumps(state))
    except OSError:
        pass


class LyricsView:
    def __init__(self, on_seek):
        self.on_seek = on_seek    # fn(video time): a line was clicked
        self.lyrics = None        # {"synced": [(t, line)]} / {"plain": [line]} / None
        self.key = None
        self.job = 0
        self.rows, self.now = [], -2
        self.times = []           # the synced lines' times, for bisect
        self.free_until = 0.0     # monotonic; don't auto-scroll before this
        self.cuts = []            # non-music (start, end)s of the video, see sponsorblock
        self.offset = 0.0         # s the lyrics are shifted later by ([ ] and right-click)
        self.last_pos = 0.0
        self.glide = Spring.feel(GLIDE)  # the scroll position, gliding to the current line
        self.anim = 0
        self.last = None
        self.loading = False
        self.build()

    def build(self):
        self.revealer = Gtk.Revealer(transition_type=Gtk.RevealerTransitionType.SLIDE_DOWN,
                                     transition_duration=280)
        view = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["lyrics"])
        self.scroll = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER,
                                         vscrollbar_policy=Gtk.PolicyType.EXTERNAL,
                                         min_content_height=HEIGHT, max_content_height=HEIGHT)
        wheel = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL)
        wheel.connect("scroll", self.on_wheel)
        self.scroll.add_controller(wheel)
        # room above the first line and below the last, so neither is stuck in the fade
        self.box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, margin_top=FADE,
                           margin_bottom=round(HEIGHT * 0.6))
        self.scroll.set_child(self.box)
        # The lines' heights are only known once laid out, which is after the panel opens
        # or the lyrics arrive: put the current line in place again each time they
        # settle. Otherwise it waits for the next line, and during a non-music section
        # that doesn't come until the music is back.
        self.scroll.get_vadjustment().connect(
            "changed", lambda _adj: self.anim or self.place(animate=False))
        view.append(FadeEdges(self.scroll, FADE))
        self.revealer.set_child(view)

        # the toggle sits off to the side of the transport, like Apple's quote bubble
        self.button = Gtk.Button(css_classes=["toggle"], valign=Gtk.Align.CENTER, sensitive=False,
                                 child=Gtk.Label(label=ICON_LYRICS, css_classes=["mono"]),
                                 tooltip_text="Lyrics (L)")
        self.button.connect("clicked", lambda _b: self.toggle())

    # ── the song ──

    def load(self, info: dict, follow) -> None:
        """Lyrics for this track, if they aren't the ones loaded: fetched on a thread,
        then follow() is called to put the right line in place."""
        key = lyrics_key(info)
        if key == self.key:
            return
        self.key, self.loading = key, True
        self.job += 1
        job = self.job
        self.set_lyrics(None, [])
        offset = load_offset(key)

        def work():
            lyrics, cuts = find_lyrics(info)
            GLib.idle_add(self.loaded, job, lyrics, cuts, offset, follow)

        threading.Thread(target=work, daemon=True).start()

    def loaded(self, job, lyrics, cuts, offset, follow) -> bool:
        if job == self.job:  # (else a newer track, or the panel closed)
            self.loading = False
            self.offset = offset
            self.set_lyrics(lyrics, cuts)
            follow()
            self.place_soon()
        return GLib.SOURCE_REMOVE

    def pause(self) -> None:
        """The panel closed: no glide, and a lookup still out is forgotten (the next open
        asks again). Lines already shown stay, so reopening on the same song is instant."""
        self.stop_glide()
        if self.loading:
            self.job += 1
            self.key, self.loading = None, False

    def clear(self) -> None:
        """No track to show lyrics for (a source with no name but its page's)."""
        if self.key is None and not self.lyrics and not self.loading:
            return
        self.job += 1
        self.key, self.loading = None, False
        self.set_lyrics(None, [])

    def set_lyrics(self, lyrics, cuts) -> None:
        self.lyrics, self.cuts = lyrics, cuts
        self.times = [t for t, _ in lyrics["synced"]] if lyrics and "synced" in lyrics else []
        self.rows, self.now = [], -2
        while child := self.box.get_first_child():
            self.box.remove(child)
        if lyrics and "synced" in lyrics:
            for t, words in lyrics["synced"]:
                row = Gtk.Button(css_classes=["lyric"], child=Gtk.Label(
                    label=lyric_markup(words), use_markup=True, xalign=0, wrap=True,
                    wrap_mode=Pango.WrapMode.WORD_CHAR, max_width_chars=1, hexpand=True))
                row.connect("clicked", lambda _b, t=t: self.jump(t))
                right = Gtk.GestureClick(button=Gdk.BUTTON_SECONDARY)
                right.connect("pressed", lambda *_a, t=t: self.sync_line(t))
                row.add_controller(right)
                self.box.append(row)
                self.rows.append(row)
            self.button.set_tooltip_text("Lyrics (L) · from LRCLIB")
        elif lyrics and "plain" in lyrics:
            plain = "\n".join(lyric_markup(line) if line.strip() else "" for line in lyrics["plain"])
            self.box.append(Gtk.Label(label=plain, use_markup=True, css_classes=["plain"], xalign=0,
                                      wrap=True, wrap_mode=Pango.WrapMode.WORD_CHAR, max_width_chars=1))
            self.button.set_tooltip_text("Lyrics (L) · from LRCLIB, not synced to this version")
        self.button.set_sensitive(bool(lyrics))
        if not lyrics:
            self.revealer.set_reveal_child(False)
            self.button.remove_css_class("on")
        elif load_state().get("lyrics_open"):
            self.show(True, remember=False)

    # ── following the song ──

    def song_time(self, pos: float) -> float:
        """Where the lyrics are at video position pos: the non-music sections left out,
        then your nudges."""
        return to_song(pos, self.cuts) - self.offset

    def follow(self, pos: float) -> None:
        self.last_pos = pos
        if not self.times:
            return
        now = bisect.bisect_right(self.times, self.song_time(pos) + LYRICS_LEAD) - 1
        if now == self.now:
            return
        self.now = now
        for i, row in enumerate(self.rows):
            for cls, on in (("now", i == now), ("past", i < now)):
                (row.add_css_class if on else row.remove_css_class)(cls)
        self.place(animate=True)

    def place(self, animate: bool) -> None:
        """Keep the current line a little above the middle, gliding there like Apple
        Music. Paused for a moment after you scroll yourself."""
        if not self.revealer.get_reveal_child() or time.monotonic() < self.free_until:
            return
        adj = self.scroll.get_vadjustment()
        if 0 <= self.now < len(self.rows):
            ok, bounds = self.rows[self.now].compute_bounds(self.box)
            if not ok:
                return
            target = bounds.origin.y + bounds.size.height / 2 - adj.get_page_size() * 0.4
        else:
            target = 0
        target = max(0, min(target, adj.get_upper() - adj.get_page_size()))
        if not animate:
            self.stop_glide()
            adj.set_value(target)
            return
        if not self.anim:  # from where it is (you may have scrolled); a glide in flight keeps its speed
            self.glide.jump(adj.get_value())
            self.last = None
            self.anim = self.scroll.add_tick_callback(self.step)
        self.glide.target = target

    def step(self, _widget, clock) -> bool:
        now = clock.get_frame_time() / 1e6
        dt = min(0.05, now - self.last) if self.last else 1 / 60
        self.last = now
        moving = self.glide.step(dt)
        self.scroll.get_vadjustment().set_value(self.glide.value)
        if moving:
            return GLib.SOURCE_CONTINUE
        self.anim = 0
        return GLib.SOURCE_REMOVE

    def stop_glide(self) -> None:
        if self.anim:
            self.scroll.remove_tick_callback(self.anim)
            self.anim = 0

    # ── what you do ──

    def shown(self) -> bool:
        return self.revealer.get_reveal_child()

    def toggle(self) -> None:
        self.show(not self.shown())

    def show(self, show: bool, remember: bool = True) -> None:
        if show and not self.lyrics:
            return
        self.revealer.set_reveal_child(show)
        (self.button.add_css_class if show else self.button.remove_css_class)("on")
        if remember:
            save_state(lyrics_open=show)
        if show:
            self.free_until = 0
            self.place_soon()

    def place_soon(self) -> None:
        """Jump to the current line once the lines are laid out: a frame's tick callbacks
        run before its layout, so on the second frame from now."""
        frames = 0

        def tick(_widget, _clock):
            nonlocal frames
            frames += 1
            if frames < 2:
                return GLib.SOURCE_CONTINUE
            self.place(animate=False)
            return GLib.SOURCE_REMOVE

        self.scroll.add_tick_callback(tick)

    def on_wheel(self, *_) -> bool:
        self.free_until = time.monotonic() + FREE
        self.stop_glide()
        return False

    def jump(self, line_time: float) -> None:
        """Jump to a lyric line (its time in the lyrics)."""
        self.free_until = 0
        self.on_seek(to_video(line_time + self.offset, self.cuts))

    def nudge(self, direction: int) -> None:
        """[ / ]: the lyrics half a second earlier or later."""
        if self.lyrics:
            self.shift(self.offset + direction * NUDGE)

    def shift(self, offset: float) -> None:
        """Shift the lyrics (+ later, - earlier) for this song; kept until it changes."""
        self.offset = round(offset, 2)
        save_offset(self.key, self.offset)
        self.now = -2  # re-pick the line even if it's the same index
        self.free_until = 0
        self.follow(self.last_pos)

    def sync_line(self, line_time: float) -> None:
        """Right-click on a line: it's the one being sung now."""
        self.shift(to_song(self.last_pos, self.cuts) - line_time)
