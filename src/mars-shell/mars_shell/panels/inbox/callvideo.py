"""CallVideo: a call's video, in the call card: theirs filling it, yours small in a corner.
Each comes from the daemon as H.264, through a pipe, as it travels (mars-inbox's video.rs),
and is decoded here by GStreamer (the GPU's decoder, through decodebin) into textures; the
newest frame is shown, an older one never waits in line. Nothing runs between calls."""

import fcntl
import os

import gi

gi.require_version("Gst", "1.0")
from gi.repository import Gdk, GLib, Gst, Gtk  # noqa: E402

from mars_shell.shared.rows import box, label  # noqa: E402

from .chat.photo import Photo  # noqa: E402

THEIRS = (400, 300)   # px: their picture in the card, a wide one (whole: bars beside it)
THEIRS_TALL = (330, 440)  # and a tall one (a phone held upright)
GROUP = 4             # pictures of a group call shown at once (the daemon's GROUP_PICTURES)
OURS = (96, 72)       # and yours, in its corner
BIG = 1.9             # the picture made bigger: this many times as wide (and tall)
SCREEN_ROOM = (0.55, 0.62)  # but within this much of the screen's width and height
# videoflip, by the quarter turns their picture comes with: WhatsApp's are counted
# counterclockwise (its encoder writes a 90° turn as 3 and 270° as 1, not as the usual
# clockwise rotation bits), so a phone held upright isn't shown upside down
FLIPS = ("none", "counterclockwise", "rotate-180", "clockwise")
MIRROR = "horizontal-flip"  # yourself from the camera, as in a mirror (as phones show you)
_started = False


def start_gst() -> None:
    global _started
    if not _started:
        Gst.init(None)
        _started = True


class Feed:
    """One pipe's video into a Photo (a place of its own size: a frame never resizes it)."""

    def __init__(self, picture: Photo, on_shape=None):
        self.picture = picture
        self.on_shape = on_shape  # on_shape(tall): the picture turned tall, or wide
        self.tall = False
        self.path = None
        self.pipeline = None
        self.fd = -1
        self.retry = 0
        self.method = FLIPS[0]  # how its picture is turned (or mirrored)
        self.frames = 0
        self.newest = None     # the latest frame not shown yet (one slot: never a backlog)
        self.drawing = False   # a draw is asked of the main loop already
        self.generation = 0    # which pipeline a frame came from (a restarted one's old frames go)

    def play(self, path: str) -> None:
        if path == self.path and self.pipeline is not None:
            return
        self.stop()
        self.path = path
        self.open()

    def open(self) -> bool:
        self.retry = 0
        if not self.path:
            return GLib.SOURCE_REMOVE
        if not os.path.exists(self.path):  # (the daemon makes it as the call's video begins)
            self.retry = GLib.timeout_add(300, self.open)
            return GLib.SOURCE_REMOVE
        start_gst()
        try:
            # read and write: there is always a writer (us), so it never ends while the
            # daemon's side opens and closes; reads wait for what comes
            self.fd = os.open(self.path, os.O_RDWR | os.O_NONBLOCK)
            flags = fcntl.fcntl(self.fd, fcntl.F_GETFL)
            fcntl.fcntl(self.fd, fcntl.F_SETFL, flags & ~os.O_NONBLOCK)
            self.pipeline = Gst.parse_launch(
                f"fdsrc fd={self.fd} ! h264parse ! decodebin ! videoconvert ! "
                f"videoflip name=flip method={self.method} ! videoconvert ! video/x-raw,format=RGBA ! "
                "appsink name=sink emit-signals=true max-buffers=1 drop=true sync=false")
        except (OSError, GLib.Error):
            self.close_pipe()
            self.retry = GLib.timeout_add(500, self.open)
            return GLib.SOURCE_REMOVE
        self.generation += 1
        generation = self.generation
        self.pipeline.get_by_name("sink").connect("new-sample", self.on_sample, generation)
        bus = self.pipeline.get_bus()
        bus.add_signal_watch()
        bus.connect("message::error", lambda _b, message: self.on_error(message, generation))
        self.pipeline.set_state(Gst.State.PLAYING)
        return GLib.SOURCE_REMOVE

    def on_error(self, message, generation: int) -> None:
        """(main loop) the decoder gave up: started again a moment later."""
        if generation != self.generation or self.path is None:
            return
        error, _debug = message.parse_error()
        print(f"mars-shell: call video: {error.message}", flush=True)
        path = self.path
        self.close_pipe()
        self.path = path
        self.retry = GLib.timeout_add(500, self.open)

    def turn(self, quarters: int) -> None:
        self.set_method(FLIPS[quarters % 4])

    def set_method(self, method: str) -> None:
        if method == self.method:
            return
        self.method = method
        if self.pipeline is not None:
            self.pipeline.get_by_name("flip").set_property("method", method)

    def on_sample(self, sink, generation: int) -> Gst.FlowReturn:
        """(GStreamer's thread) a frame: handed to the main loop as a texture, in one slot
        (a newer frame takes an older one's place; one draw is asked for at a time)."""
        sample = sink.emit("pull-sample")
        if sample is None:
            return Gst.FlowReturn.OK
        caps = sample.get_caps().get_structure(0)
        width, height = caps.get_value("width"), caps.get_value("height")
        buffer = sample.get_buffer()
        ok, mapped = buffer.map(Gst.MapFlags.READ)
        if not ok:
            return Gst.FlowReturn.OK
        data = GLib.Bytes.new(bytes(mapped.data))
        buffer.unmap(mapped)
        texture = Gdk.MemoryTexture.new(width, height, Gdk.MemoryFormat.R8G8B8A8, data, width * 4)
        self.newest = (generation, texture)
        if not self.drawing:
            self.drawing = True
            GLib.idle_add(self.show)
        return Gst.FlowReturn.OK

    def show(self) -> bool:
        self.drawing = False
        newest, self.newest = self.newest, None
        if newest is not None and newest[0] == self.generation and self.pipeline is not None:
            self.frames += 1
            texture = newest[1]
            tall = texture.get_height() > texture.get_width()
            if tall != self.tall:
                self.tall = tall
                if self.on_shape:
                    self.on_shape(tall)
            self.picture.set_texture(texture)
        return GLib.SOURCE_REMOVE

    def close_pipe(self) -> None:
        if self.retry:
            GLib.source_remove(self.retry)
            self.retry = 0
        if self.pipeline is not None:
            self.pipeline.get_bus().remove_signal_watch()
            self.pipeline.set_state(Gst.State.NULL)
            self.pipeline = None
        if self.fd >= 0:
            os.close(self.fd)
            self.fd = -1
        self.generation += 1  # (frames still on their way are from what's gone)

    def stop(self) -> None:
        self.close_pipe()
        self.path = None
        self.frames = 0
        self.newest = None
        self.picture.set_texture(None)


class CallVideo(Gtk.Overlay):
    """show(call): their video and yours as the call says (its video_in, video_out,
    their_video, camera, sharing, turned); stop() lets go of both. grow(big, room): their
    picture bigger (within room: the screen's size) or back."""

    def __init__(self, on_resized=None):
        self.on_resized = on_resized  # their picture's place changed size
        self.big = False
        self.room = None
        # theirs whole (a phone's picture is upright: bars beside it, not half of it cut away)
        self.theirs = theirs = Photo(None, *THEIRS, fit=True, css_classes=["theirs"])
        # a group call's: a picture each, side by side (GROUP at most), each named
        self.many = Gtk.Grid(column_spacing=2, row_spacing=2, halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.tiles: list[tuple[Gtk.Overlay, Photo, Feed, Gtk.Label]] = []
        for i in range(GROUP):
            photo = Photo(None, THEIRS[0] // 2, THEIRS[1] // 2, fit=True, css_classes=["theirs"])
            name = label("", "tile-name", halign=Gtk.Align.START, valign=Gtk.Align.END)
            tile = Gtk.Overlay(child=photo, visible=False)
            tile.add_overlay(name)
            self.many.attach(tile, i % 2, i // 2, 1, 1)
            self.tiles.append((tile, photo, Feed(photo), name))
        self.shown_many = 0
        self.stack = Gtk.Stack()
        self.stack.add_named(theirs, "one")
        self.stack.add_named(self.many, "many")
        super().__init__(child=self.stack, css_classes=["callvideo"], overflow=Gtk.Overflow.HIDDEN)
        self.waiting = label("Their camera is off", "sub", halign=Gtk.Align.CENTER, valign=Gtk.Align.CENTER)
        self.add_overlay(self.waiting)
        ours = Photo(None, *OURS, css_classes=["ours"], halign=Gtk.Align.END, valign=Gtk.Align.END)
        self.ours_box = box(False, halign=Gtk.Align.END, valign=Gtk.Align.END)
        self.ours_box.append(ours)
        self.add_overlay(self.ours_box)
        self.theirs_feed, self.ours_feed = Feed(theirs, self.reshaped), Feed(ours)

    def show(self, call: dict) -> None:
        """Theirs filling it and yours in the corner; before theirs comes (still ringing,
        their camera off), yours fills it instead, as a phone shows it."""
        if call.get("group"):
            return self.show_group(call)
        self.stack.set_visible_child_name("one")
        self.stop_tiles()
        their = bool(call.get("their_video")) and bool(call.get("video_in"))
        mine = (bool(call.get("camera")) or bool(call.get("sharing"))) and bool(call.get("video_out"))
        # yourself as in a mirror; a shared screen as it is (mirrored, its words read backwards)
        yours = FLIPS[0] if call.get("sharing") else MIRROR
        if their:
            self.theirs_feed.play(call["video_in"])
            self.theirs_feed.turn(int(call.get("turned", 0)))
        elif mine:
            self.theirs_feed.play(call["video_out"])
            self.theirs_feed.set_method(yours)
        else:
            self.theirs_feed.stop()
        self.waiting.set_visible(not their and not mine)
        self.waiting.set_label("Their camera is off" if call.get("state") == "active" else "Ringing…")
        if mine and their:
            self.ours_feed.play(call["video_out"])
            self.ours_feed.set_method(yours)
        else:
            self.ours_feed.stop()
        self.ours_box.set_visible(mine and their)

    def show_group(self, call: dict) -> None:
        """A group call: the pictures of whoever's camera is on, side by side, each named;
        yours in the corner (or alone, filling it, while nobody else's is on)."""
        pictures = list(call.get("pictures") or [])[:GROUP]
        names = {person[0]: person[1] for person in call.get("people") or []}
        mine = (bool(call.get("camera")) or bool(call.get("sharing"))) and bool(call.get("video_out"))
        yours = FLIPS[0] if call.get("sharing") else MIRROR
        self.shown_many = len(pictures)
        if pictures:
            self.stack.set_visible_child_name("many")
            self.theirs_feed.stop()
            self.lay_tiles()
            for (tile, _photo, feed, name), (who, path, turned) in zip(self.tiles, pictures):
                tile.set_visible(True)
                feed.play(path)
                feed.turn(int(turned))
                name.set_label(names.get(who, ""))
            for tile, _photo, feed, _name in self.tiles[len(pictures):]:
                tile.set_visible(False)
                feed.stop()
        else:
            self.stack.set_visible_child_name("one")
            self.stop_tiles()
            if mine:
                self.theirs_feed.play(call["video_out"])
                self.theirs_feed.set_method(yours)
            else:
                self.theirs_feed.stop()
        self.waiting.set_visible(not pictures and not mine)
        self.waiting.set_label("Nobody's camera is on" if call.get("state") == "active" else "Ringing…")
        if mine and pictures:
            self.ours_feed.play(call["video_out"])
            self.ours_feed.set_method(yours)
        else:
            self.ours_feed.stop()
        self.ours_box.set_visible(mine and bool(pictures))

    def lay_tiles(self) -> None:
        """The tiles' size, from the picture's place: one fills it, two share it side by
        side, three or four in two rows."""
        width, height = self.theirs.size
        count = self.shown_many
        tile = (width, height) if count <= 1 else (width // 2 - 1, height) if count == 2 else \
            (width // 2 - 1, height // 2 - 1)
        for _tile, photo, _feed, _name in self.tiles:
            photo.size = tile
            photo.queue_resize()

    def stop_tiles(self) -> None:
        self.shown_many = 0
        for tile, _photo, feed, _name in self.tiles:
            tile.set_visible(False)
            feed.stop()

    def reshaped(self, _tall: bool) -> None:
        self.grow(self.big, self.room)
        if self.on_resized:
            self.on_resized()

    def grow(self, big: bool, room: tuple[int, int] | None) -> int:
        """Their picture bigger or back (within room: the screen's size); its width now."""
        self.big, self.room = big, room
        width, height = THEIRS_TALL if self.theirs_feed.tall else THEIRS
        if big:
            width, height = round(width * BIG), round(height * BIG)
            if room:
                shrink = min(1.0, room[0] * SCREEN_ROOM[0] / width, room[1] * SCREEN_ROOM[1] / height)
                width, height = round(width * shrink), round(height * shrink)
        self.theirs.size = (width, height)
        self.theirs.queue_resize()
        if self.shown_many:
            self.lay_tiles()
        return width

    def stop(self) -> None:
        self.theirs_feed.stop()
        self.ours_feed.stop()
        self.stop_tiles()
        self.theirs_feed.tall = False
