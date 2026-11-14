"""Audio output streams, kept current: what each process is actually playing.

An MPRIS endpoint describes at most one source, but an app can play several at once
behind it (a browser's tabs, an Electron app's webviews): Firefox/Zen and Chromium
front only the source that most recently started playing. Each source still has its
own output stream, named after what it plays, so the streams show what the endpoint
leaves out. players.Players.hidden() pairs them with their endpoints.

Read through PipeWire's PulseAudio side (pactl): `pactl subscribe` says when a stream
comes, goes or changes, and `pactl -f json list sink-inputs` lists them. That's quiet
(one event per stream change); pw-dump --monitor streams every param update in the graph.
"""

import json

from gi.repository import Gio, GLib

SETTLE_MS = 120  # a stream starting is a burst of events: list once they settle

QUIET = Gio.SubprocessFlags.STDOUT_PIPE | Gio.SubprocessFlags.STDERR_SILENCE


class Streams:
    """The output streams that are running (not corked), as {serial, pid, name}.
    on_change() after the list changes. close() stops watching."""

    def __init__(self, on_change):
        self.on_change = on_change
        self.items: list[dict] = []
        self.cancel = Gio.Cancellable()
        self.timer = 0
        self.busy = self.again = False  # a listing is out / another is wanted after it
        try:
            self.watch = Gio.Subprocess.new(["pactl", "subscribe"], QUIET)
        except GLib.Error:  # no pactl: no streams, and nothing else changes
            self.watch = None
            return
        self.events = Gio.DataInputStream.new(self.watch.get_stdout_pipe())
        self.events.read_line_async(GLib.PRIORITY_LOW, self.cancel, self.on_event)
        self.list()

    def close(self) -> None:
        self.cancel.cancel()
        if self.timer:
            GLib.source_remove(self.timer)
            self.timer = 0
        if self.watch:
            self.watch.force_exit()
            self.watch = None
        self.on_change = lambda: None

    def on_event(self, stream, result):
        try:
            line, _ = stream.read_line_finish_utf8(result)
        except GLib.Error:  # cancelled
            return
        if line is None:  # pactl went away (the server restarted): keep what we have
            return
        if "sink-input" in line and not self.timer:
            self.timer = GLib.timeout_add(SETTLE_MS, self.settled)
        stream.read_line_async(GLib.PRIORITY_LOW, self.cancel, self.on_event)

    def settled(self):
        self.timer = 0
        self.list()
        return GLib.SOURCE_REMOVE

    def list(self) -> None:
        if self.busy:
            self.again = True
            return
        try:
            proc = Gio.Subprocess.new(["pactl", "-f", "json", "list", "sink-inputs"], QUIET)
        except GLib.Error:
            return
        self.busy = True
        proc.communicate_utf8_async(None, self.cancel, self.listed)

    def listed(self, proc, result):
        self.busy = False
        try:
            _ok, out, _err = proc.communicate_utf8_finish(result)
        except GLib.Error:  # cancelled
            return
        items = parse(out or "")
        if self.again:
            self.again = False
            self.list()
        if items is not None and items != self.items:
            self.items = items
            self.on_change()


def parse(out: str) -> list[dict] | None:
    try:
        inputs = json.loads(out)
    except ValueError:
        return None
    items = []
    for s in inputs:
        props = s.get("properties") or {}
        if s.get("corked"):
            continue
        try:
            pid = int(props.get("application.process.id") or 0)
            serial = int(props.get("object.serial") or s.get("index") or 0)
        except ValueError:
            continue
        if pid:
            items.append({"serial": serial, "pid": pid, "name": props.get("media.name") or ""})
    return items


def descends(pid: int, ancestor: int) -> bool:
    """pid is ancestor, or one of its children's children: Chromium and Electron play
    from a helper process, while the endpoint is the browser's main one."""
    for _ in range(16):
        if pid == ancestor:
            return True
        if pid <= 1:
            return False
        try:
            stat = open(f"/proc/{pid}/stat").read()
        except OSError:
            return False
        pid = int(stat.rpartition(")")[2].split()[1])  # after "(comm)": state, ppid
    return False
