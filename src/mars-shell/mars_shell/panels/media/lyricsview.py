"""The panel's lyrics: every line, the one being sung bright and kept
a little above the middle, gliding there as the song goes. Where the lyrics time each
word (NetEase's do), that line lights up word by word as it's sung (widgets.SungLine). A click on a line jumps to
it; a right-click says "this is the line being sung now" (as do [ and ], half a second
at a time), and that shift is kept for the song (lyrics.save_offset). Each shift is
confirmed by a small caption in the top corner ("Lyrics 0.5 s later") that fades out.
Until you shift them, the lyrics find their own shift by listening while the panel is
open (autosync), and say so in the same caption when it moves them noticeably.

LyricsView owns the lyrics, the revealer they sit in and the toggle button; the panel
places both and tells it where the track is (follow).
"""

import bisect
import json
import threading
import time

from gi.repository import Gdk, GLib, Gtk, Pango

from mars_shell.shared.motion import Glide, Presence, Ticker, press
from mars_shell.shared.tokens import SLIDE_MS

from .common import ICON_LYRICS, STATE
from .autosync import AutoSync, saved as saved_shift
from .lyrics import LYRICS_LEAD, find_lyrics, load_offset, lyric_markup, lyrics_key, save_offset
from .sponsorblock import to_song, to_video
from .widgets import FadeEdges, SungLine

HEIGHT = 200  # px of the expanded lyrics
FADE = 36     # px over which they fade out at its top and bottom
FREE = 3.0    # s auto-scroll waits after you scroll the lyrics yourself
NUDGE = 0.5   # s per [ / ]
NOTE_MS = 1400  # how long the caption saying how far they're shifted stays
NOTICE = 0.3    # s: a shift found on its own this big is mentioned in the caption
# The panel learns the position a few times a second; between, the lyrics keep time
# themselves, catching up with what it says by running a little faster or slower
# (never back), unless it's further off than RESYNC (a seek): then they jump.
RESYNC = 0.5  # s
CATCH_UP = 0.2  # most the clock runs faster or slower than the music, catching up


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
        self.offset = 0.0         # s the lyrics are shifted later by ([ ] and right-click, or autosync)
        self.manual = False       # the shift was set by hand: autosync leaves it be
        self.auto = AutoSync(self.auto_shift)
        self.last_pos = 0.0
        self.clock_pos, self.clock_at, self.clock_rate, self.running = 0.0, 0.0, 1.0, False
        self.sung = None          # the SungLine being sung, if the current line is one
        self.settle_frames = 0    # frames place_soon() has waited
        self.loading = False
        self.note_timer = None    # the shift caption's leave
        self.build()

    def build(self):
        self.revealer = Gtk.Revealer(transition_type=Gtk.RevealerTransitionType.SLIDE_DOWN,
                                     transition_duration=SLIDE_MS)
        view = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, css_classes=["lyrics"])
        self.scroll = Gtk.ScrolledWindow(hscrollbar_policy=Gtk.PolicyType.NEVER,
                                         vscrollbar_policy=Gtk.PolicyType.EXTERNAL,
                                         min_content_height=HEIGHT, max_content_height=HEIGHT)
        wheel = Gtk.EventControllerScroll(flags=Gtk.EventControllerScrollFlags.VERTICAL)
        wheel.connect("scroll", self.on_wheel)
        self.scroll.add_controller(wheel)
        self.glide = Glide(self.scroll)  # gliding to the current line
        self.settler = Ticker(self.scroll, self.settle_step)  # place_soon()'s wait
        # room above the first line and below the last, so neither is stuck in the fade
        self.box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, margin_top=FADE,
                           margin_bottom=round(HEIGHT * 0.6))
        self.scroll.set_child(self.box)
        # The lines' heights are only known once laid out, which is after the panel opens
        # or the lyrics arrive: put the current line in place again each time they
        # settle. Otherwise it waits for the next line, and during a non-music section
        # that doesn't come until the music is back.
        self.scroll.get_vadjustment().connect(
            "changed", lambda _adj: self.glide.running or self.place(animate=False))
        over = Gtk.Overlay(child=FadeEdges(self.scroll, FADE))
        # what [ / ] or a right-click just did, in the corner above the lines (shift())
        self.note = Gtk.Label(css_classes=["caption", "num"])
        self.note_shown = Presence(self.note, origin=(1, 0))
        self.note_shown.set_properties(halign=Gtk.Align.END, valign=Gtk.Align.START,
                                       margin_end=6, can_target=False, visible=False)
        over.add_overlay(self.note_shown)
        view.append(over)
        self.revealer.set_child(view)

        # the toggle sits off to the side of the transport, a quote bubble
        self.button = Gtk.Button(css_classes=["bare", "toggle"], valign=Gtk.Align.CENTER, sensitive=False,
                                 child=Gtk.Label(label=ICON_LYRICS, css_classes=["mono"]),
                                 tooltip_text="Lyrics (L)")
        self.button.connect("clicked", lambda _b: self.toggle())
        self.sink = press(self.button)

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
        self.auto.stop()
        offset = load_offset(key)

        def work():
            lyrics, cuts = find_lyrics(info)
            GLib.idle_add(self.loaded, job, lyrics, cuts, offset, follow)

        threading.Thread(target=work, daemon=True).start()

    def loaded(self, job, lyrics, cuts, offset, follow) -> bool:
        if job == self.job:  # (else a newer track, or the panel closed)
            self.loading = False
            self.manual = offset is not None
            if not self.manual:  # what autosync found before, or it listens for it now
                offset = saved_shift(self.key, lyrics) if lyrics else None
                self.auto.start(self.key, lyrics)
            self.offset = offset or 0.0
            self.set_lyrics(lyrics, cuts)
            follow()
            self.place_soon()
        return GLib.SOURCE_REMOVE

    def pause(self) -> None:
        """The panel closed: no glide, and a lookup still out is forgotten (the next open
        asks again). Lines already shown stay, so reopening on the same song is instant."""
        self.glide.stop()
        self.sink.settle()
        self.auto.pause()
        if self.sung:
            self.sung.set_active(False)
            self.sung.settle()
            self.sung = None
            self.now = -2
        if self.loading:
            self.job += 1
            self.key, self.loading = None, False

    def clear(self) -> None:
        """No track to show lyrics for (a source with no name but its page's)."""
        if self.key is None and not self.lyrics and not self.loading:
            return
        self.job += 1
        self.key, self.loading = None, False
        self.auto.stop()
        self.set_lyrics(None, [])

    def set_lyrics(self, lyrics, cuts) -> None:
        self.lyrics, self.cuts = lyrics, cuts
        self.times = [t for t, _ in lyrics["synced"]] if lyrics and "synced" in lyrics else []
        self.rows, self.now, self.sung = [], -2, None
        while child := self.box.get_first_child():
            self.box.remove(child)
        if lyrics and "synced" in lyrics:
            timed = lyrics.get("words") or []
            for i, (t, words) in enumerate(lyrics["synced"]):
                line = SungLine(timed[i], self.lyric_time) if i < len(timed) and timed[i] else Gtk.Label(
                    label=lyric_markup(words), use_markup=True, xalign=0, wrap=True,
                    wrap_mode=Pango.WrapMode.WORD_CHAR, max_width_chars=1, hexpand=True)
                row = Gtk.Button(css_classes=["plain", "lyric"], child=line)
                row.connect("clicked", lambda _b, t=t: self.jump(t))
                right = Gtk.GestureClick(button=Gdk.BUTTON_SECONDARY)
                right.connect("pressed", lambda *_a, t=t: self.sync_line(t))
                row.add_controller(right)
                self.box.append(row)
                self.rows.append(row)
            self.button.set_tooltip_text("Lyrics (L) · word by word, from NetEase" if timed
                                         else "Lyrics (L) · from LRCLIB")
        elif lyrics and "plain" in lyrics:
            plain = "\n".join(lyric_markup(line) if line.strip() else "" for line in lyrics["plain"])
            self.box.append(Gtk.Label(label=plain, use_markup=True, css_classes=["unsynced"], xalign=0,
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

    def lyric_time(self) -> tuple[float, bool]:
        """(Where the lyrics are now, whether they're moving): the position the panel last
        gave, run on since then at the clock's rate while playing."""
        pos = self.clock_pos
        if self.running:
            pos += (time.monotonic() - self.clock_at) * self.clock_rate
        return self.song_time(pos), self.running

    def follow(self, pos: float, playing: bool = False) -> None:
        """Where the track is (playing: it's moving on from there)."""
        self.last_pos = pos
        now = time.monotonic()
        if playing and self.running:
            kept = self.clock_pos + (now - self.clock_at) * self.clock_rate
            off = pos - kept
            if abs(off) < RESYNC:
                pos, self.clock_rate = kept, 1 + max(-CATCH_UP, min(CATCH_UP, off))
            else:
                self.clock_rate = 1.0
        else:
            self.clock_rate = 1.0
        self.clock_pos, self.clock_at, self.running = pos, now, playing
        if not self.times:
            return
        if not self.manual:
            self.auto.mark(now, to_song(pos, self.cuts), playing)
        line = bisect.bisect_right(self.times, self.song_time(pos) + LYRICS_LEAD) - 1
        if line != self.now:
            self.now = line
            for i, row in enumerate(self.rows):
                for cls, on in (("now", i == line), ("past", i < line)):
                    (row.add_css_class if on else row.remove_css_class)(cls)
            sung = self.rows[line].get_child() if 0 <= line < len(self.rows) else None
            sung = sung if isinstance(sung, SungLine) else None
            if sung is not self.sung:
                if self.sung:
                    self.sung.set_active(False)
                self.sung = sung
                if sung:
                    sung.set_active(True)
            self.place(animate=True)
        if self.sung:
            self.sung.wake()

    def place(self, animate: bool) -> None:
        """Keep the current line a little above the middle, gliding there. Paused for a
        moment after you scroll yourself."""
        if not self.revealer.get_reveal_child() or time.monotonic() < self.free_until:
            return
        if 0 <= self.now < len(self.rows):
            ok, bounds = self.rows[self.now].compute_bounds(self.box)
            if not ok:
                return
            page = self.scroll.get_vadjustment().get_page_size()
            target = bounds.origin.y + bounds.size.height / 2 - page * 0.4
        else:
            target = 0
        # from where it is (you may have scrolled); a glide in flight keeps its speed
        self.glide.to(target, animate)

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
        self.settle_frames = 0
        self.settler.run()

    def settle_step(self, _dt) -> bool:
        self.settle_frames += 1
        if self.settle_frames < 2:
            return True
        self.place(animate=False)
        return False

    def on_wheel(self, *_) -> bool:
        self.free_until = time.monotonic() + FREE
        self.glide.stop()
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
        self.manual = True
        self.auto.stop()
        self.offset = round(offset, 2)
        save_offset(self.key, self.offset)
        self.now = -2  # re-pick the line even if it's the same index
        self.free_until = 0
        self.follow(self.last_pos, self.running)
        self.show_note()

    def auto_shift(self, shift: float) -> None:
        """autosync found how far off the lyrics are."""
        if self.manual or not self.times:
            return
        moved = abs(shift - self.offset)
        self.offset = shift
        self.now = -2
        pos = self.clock_pos + ((time.monotonic() - self.clock_at) * self.clock_rate if self.running else 0)
        self.follow(pos, self.running)
        if moved >= NOTICE:
            self.show_note("Lyrics matched to the song")

    def show_note(self, text: str | None = None) -> None:
        """A caption for a moment: text, or how far the lyrics are shifted now."""
        amount = f"{abs(self.offset):g} s"
        self.note.set_label(text or ("Lyrics as timed" if not self.offset
                                     else f"Lyrics {amount} {'later' if self.offset > 0 else 'earlier'}"))
        if not self.note_shown.get_visible() or self.note_shown.after_leave:
            self.note_shown.set_visible(True)
            self.note_shown.enter()
        if self.note_timer:
            GLib.source_remove(self.note_timer)
        self.note_timer = GLib.timeout_add(NOTE_MS, self.hide_note)

    def hide_note(self) -> bool:
        self.note_timer = None
        self.note_shown.leave(then=lambda: self.note_shown.set_visible(False))
        return GLib.SOURCE_REMOVE

    def sync_line(self, line_time: float) -> None:
        """Right-click on a line: it's the one being sung now."""
        self.shift(to_song(self.last_pos, self.cuts) - line_time)
