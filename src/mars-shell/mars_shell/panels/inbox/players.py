"""Players: GTK's media players, handed out and let go safely, and a file that is still
coming fed to one as it is checked (Feed).

A player is never let go at once. GTK's GStreamer player crashes the whole process when
it is finalized while its own thread is still busy (that thread then finalizes it, or
touches what finalizing freed: seen 2026-11-13 stepping quickly through videos, as
SIGSEGV and as an abort in g_mutex_clear). So a player given back is stopped, held
RETIRE_S until its thread has nothing left to say, and only then let go (from here, the
main loop). Nor is one used twice: given another file, GTK's player keeps the first one's
state (its length, a frozen clock). take() a player, give() it back; whatever was
connected to it through take() is disconnected as it is given back.

A Feed is a video being fetched, played as it comes: the daemon says how far from the
start is checked (its Checked signal: grow()), a thread copies that much from the file
into a pipe, and the player reads the pipe as a stream (GioUnix.InputStream: opened as a
file, GIO takes a pipe for an empty file and the player ends at once). It can't seek
until the file is whole; then the viewer moves the player onto the file itself (where it
was)."""

import os
import threading

import gi

gi.require_version("GioUnix", "2.0")
from gi.repository import Gio, GioUnix, GLib, Gtk  # noqa: E402

CHUNK = 256 * 1024   # copied into the pipe at a time
RETIRE_S = 10        # a player given back is let go this long after


class Players:
    def __init__(self):
        # (every one handed out is held here: one nothing else held would be finalized
        # at once)
        self.busy: dict[int, Gtk.MediaFile] = {}
        self.handlers: dict[int, list[int]] = {}
        self.retiring: list[Gtk.MediaFile] = []

    def take(self, source: str | Gio.InputStream, loop: bool = False, muted: bool = False,
             **handlers) -> Gtk.MediaFile:
        """A new player for a file (a path) or a stream (a Feed's), not yet playing.
        loop: round again at its end (GTK's own looping stops on its last frame here).
        handlers: notify_... callbacks, disconnected when it is given back."""
        media = Gtk.MediaFile.new()
        media.set_muted(muted)
        ids = []
        if loop:
            ids.append(media.connect("notify::ended", lambda m, _p: m.get_ended() and (m.seek(0), m.play())))
        for name, fn in handlers.items():
            ids.append(media.connect(name.replace("_", "-").replace("notify-", "notify::"), fn))
        self.handlers[id(media)] = ids
        self.busy[id(media)] = media
        if isinstance(source, Gio.InputStream):
            media.set_input_stream(source)
        else:
            media.set_file(Gio.File.new_for_path(source))
        return media

    def give(self, media: Gtk.MediaFile | None) -> None:
        """Done with it: stopped now (cleared: paused while it is still starting, it can
        fail), let go RETIRE_S later."""
        if media is None or self.busy.pop(id(media), None) is None:
            return
        for handler in self.handlers.pop(id(media), []):
            media.disconnect(handler)
        media.clear()
        self.retiring.append(media)
        GLib.timeout_add_seconds(RETIRE_S, self.let_go, media)

    def let_go(self, media: Gtk.MediaFile) -> bool:
        self.retiring.remove(media)
        return GLib.SOURCE_REMOVE


PLAYERS = Players()


class Feed:
    """A file still coming (`path`), handed to a player through a pipe as far as it is
    checked. grow(upto) as the daemon says; done() once it is whole; stop() to let go."""

    def __init__(self, path: str, whole_size: int):
        self.path, self.size = path, whole_size
        self.reading, self.writing = os.pipe()
        self.upto = 0
        self.whole = self.stopped = False
        self.failed = False
        self.lock = threading.Condition()
        self.file = open(path, "rb")  # (opened now: when it is renamed whole, this still reads it)
        threading.Thread(target=self.pump, name="inbox-feed", daemon=True).start()

    def source(self) -> Gio.InputStream:
        """The pipe's reading end, as the player's stream (which closes it, once done)."""
        return GioUnix.InputStream.new(self.reading, True)

    def grow(self, upto: int) -> None:
        with self.lock:
            if upto > self.upto:
                self.upto = upto
                self.whole = self.whole or (self.size > 0 and upto >= self.size)
                self.lock.notify()

    def fail(self) -> None:
        with self.lock:
            self.failed = self.stopped = True
            self.lock.notify()

    def stop(self) -> None:
        """Let go: the copying ends (one waiting on a paused player ends as the player's
        stream is closed: the pipe breaks)."""
        with self.lock:
            self.stopped = True
            self.lock.notify()

    def pump(self) -> None:
        sent = 0
        try:
            while True:
                with self.lock:
                    while not self.stopped and sent >= self.upto and not self.whole:
                        self.lock.wait()
                    if self.stopped or (self.whole and sent >= self.upto):
                        break
                    upto = self.upto
                self.file.seek(sent)
                data = self.file.read(min(CHUNK, upto - sent))
                if not data:
                    break
                os.write(self.writing, data)  # (waits while the player is paused: fine)
                sent += len(data)
        except OSError:
            pass  # (the player went away)
        finally:
            self.file.close()
            os.close(self.writing)  # the player sees its end
