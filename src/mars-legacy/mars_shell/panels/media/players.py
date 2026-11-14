"""Every MPRIS player (through Playerctl), which one is shown, and where it is in its
track: the bar feed, the lock screen and the panel all read them through Players.

A player here is an MPRIS endpoint: the thing that can be controlled. An app may be
playing more than its endpoint describes (see streams); hidden() lists the rest.
"""

import json
import re
import time
from pathlib import Path
from urllib.parse import unquote, urlparse

import gi

gi.require_version("Playerctl", "2.0")
from gi.repository import Gio, GLib, Playerctl  # noqa: E402

from .common import CHOICE, CLOCK, KNOWN, read_choice, youtube_thumb  # noqa: E402
from .streams import Streams, descends  # noqa: E402

PLAYING = Playerctl.PlaybackStatus.PLAYING
PAUSED = Playerctl.PlaybackStatus.PAUSED
FROZEN_AFTER = 1.5  # s a playing player's position may stand still before we stop believing it
SAMPLE_EVERY = 2.0  # s between asking a player where it is; in between, our own clock counts
RECHECK = 0.5       # s until the next ask after a position that may be Firefox's drop to 0
PID_RETRY = 30.0    # s before asking the bus again whose process a player is, after it couldn't say


def track(player) -> dict:
    """The current track's metadata, flattened."""
    try:
        meta = player.props.metadata
        d = meta.unpack() if meta else {}
    except GLib.Error:
        d = {}
    artist = d.get("xesam:artist") or []
    artist = ", ".join(artist) if isinstance(artist, list) else str(artist)
    title = d.get("xesam:title") or ""
    if not title and d.get("xesam:url"):  # a bare file in a video player
        title = unquote(Path(urlparse(d["xesam:url"]).path).name)
    try:
        length = int(d.get("mpris:length") or 0) / 1e6
    except (TypeError, ValueError):
        length = 0.0
    return {"title": title, "artist": artist, "album": d.get("xesam:album") or "",
            "length": length, "art": d.get("mpris:artUrl") or "", "url": d.get("xesam:url") or ""}


_identities = {}  # instance -> its name, asked once
_pids = {}  # instance -> (the process that owns its bus name, when asked); 0 when the bus couldn't say


def forget(instance: str) -> None:
    """The player is gone: drop what was asked about it (names carry PIDs: nothing comes back)."""
    _identities.pop(instance, None)
    _pids.pop(instance, None)


def identity(player) -> str:
    """The player's own name for itself ("Spotify", "Mozilla Zen"), else its bus name."""
    instance = player.props.player_instance
    if instance not in _identities:
        name = player.props.player_name.capitalize()
        try:
            proxy = Gio.DBusProxy.new_for_bus_sync(
                Gio.BusType.SESSION,
                Gio.DBusProxyFlags.DO_NOT_AUTO_START | Gio.DBusProxyFlags.DO_NOT_CONNECT_SIGNALS,
                None, f"org.mpris.MediaPlayer2.{instance}", "/org/mpris/MediaPlayer2",
                "org.mpris.MediaPlayer2", None)
            value = proxy.get_cached_property("Identity")
            if value and value.unpack():
                name = value.unpack()
        except GLib.Error:
            pass
        name = re.sub(r"^Mozilla\s+", "", name)  # Zen calls itself "Mozilla zen"
        _identities[instance] = name[:1].upper() + name[1:]
    return _identities[instance]


def endpoint_pid(player) -> int:
    """The process behind the player's bus name, or 0. A failed ask (a blocking call) is
    kept for PID_RETRY, so a refresh doesn't repeat it."""
    instance = player.props.player_instance
    pid, asked = _pids.get(instance, (0, 0.0))
    if pid or time.monotonic() - asked < PID_RETRY:
        return pid
    try:
        bus = Gio.bus_get_sync(Gio.BusType.SESSION, None)
        reply = bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
                              "GetConnectionUnixProcessID",
                              GLib.Variant("(s)", (f"org.mpris.MediaPlayer2.{instance}",)),
                              GLib.VariantType("(u)"), Gio.DBusCallFlags.NONE, 1000, None)
        pid = reply.unpack()[0]
    except GLib.Error:
        pid = 0
    _pids[instance] = (pid, time.monotonic())
    return pid


def folded(text: str) -> str:
    """Letters and digits only, lowercased: a title as it compares across sources."""
    return "".join(c for c in text.casefold() if c.isalnum())


def same_source(stream_name: str, title: str) -> bool:
    """A stream's name is the endpoint's title, or holds it: a browser names a stream
    after its page ("(3) Song - Site"), and the endpoint after the media on it ("Song")."""
    a, b = folded(stream_name), folded(title)
    return bool(a and b) and (b in a or a in b)


def stream_title(name: str, suffix: str = "") -> str:
    """A stream's name as a title: without a page's unread count, "(3) ", or the
    suffix its app adds to every name (see wrapping)."""
    if suffix and name.endswith(suffix) and len(name) > len(suffix):
        name = name[: -len(suffix)]
    return re.sub(r"^\(\d+\+?\)\s+", "", name).strip()


def wrapping(stream_name: str, title: str) -> str:
    """What a stream's name adds after the title it's named for: a page's " - Site",
    learned from the stream an endpoint describes, to take off its siblings."""
    at = stream_name.find(title)
    return stream_name[at + len(title):] if title and at >= 0 else ""


def coalesced(fn):
    """A function that runs fn once, when the main loop is next idle, however
    many times it's called before then: a burst of player signals is one update."""
    pending = False

    def run():
        nonlocal pending
        pending = False
        fn()
        return GLib.SOURCE_REMOVE

    def request(*_):
        nonlocal pending
        if not pending:
            pending = True
            GLib.idle_add(run)

    return request


class Players:
    """Every MPRIS player, and which one to show. Its listeners (add_listener; on_change
    is the first) are called once per burst of changes: players coming and going, track,
    play state, a seek. One instance serves everyone in a process (the bar keeps it; the
    panel listens to the bar's while open), so each signal is handled once.
    keep_clock: write the position clock to CLOCK on every change. Only the bar does,
    as it's always running; a Players started later reads it once, at its first look.
    streams: also follow the audio streams, for hidden() (see follow_streams).
    close() lets go of all of it."""

    def __init__(self, on_change=None, keep_clock: bool = False, streams: bool = False):
        self.listeners = [on_change] if on_change else []
        self.keep_clock = keep_clock
        self.known, self.known_loaded = {}, False  # see track()
        self.clocks = None  # see position()
        self.tracks: dict[str, dict] = {}  # instance -> track(), until its metadata changes
        self.showing = None  # shown(), until anything changes
        self.started: dict[str, float] = {}  # instance -> when it last started playing
        self.chosen = read_choice()
        self.handlers = []  # (object, handler id): every signal we hold, for close()
        self.streams = None  # see hidden()
        self.resample: set[str] = set()  # instances whose clock the next settle() samples
        self.settle = coalesced(self.settled)
        self.manager = Playerctl.PlayerManager()
        self.listen(self.manager, "name-appeared", self.on_appeared)
        self.listen(self.manager, "player-vanished", self.on_vanished)
        for name in self.manager.props.player_names:
            self.manage(name, new=False)
        # the panel's tabs write CHOICE; whoever else is running follows it
        self.monitor = Gio.File.new_for_path(str(CHOICE)).monitor_file(Gio.FileMonitorFlags.NONE, None)
        self.listen(self.monitor, "changed", self.on_choice_file)
        if streams:
            self.follow_streams(True)

    def listen(self, obj, signal: str, fn) -> None:
        self.handlers.append((obj, obj.connect(signal, fn)))

    def add_listener(self, fn) -> None:
        if fn not in self.listeners:
            self.listeners.append(fn)

    def remove_listener(self, fn) -> None:
        if fn in self.listeners:
            self.listeners.remove(fn)

    def follow_streams(self, on: bool) -> None:
        """Follow the audio streams too (a pactl process), so hidden() has something to
        say: the panel does while it's open; the bar never needs them."""
        if on and not self.streams:
            self.streams = Streams(self.changed)
        elif not on and self.streams:
            self.streams.close()
            self.streams = None
            self.changed()

    def close(self) -> None:
        """Disconnect from every player and the choice file. The handlers are closures
        over self held on the GObject side, so they'd otherwise keep it all alive."""
        for obj, handler in self.handlers:
            if obj.handler_is_connected(handler):
                obj.disconnect(handler)
        self.handlers.clear()
        self.monitor.cancel()
        if self.streams:
            self.streams.close()
        self.listeners.clear()
        self.manager = self.monitor = self.streams = None

    def changed(self, *_) -> None:
        """Something about the players changed: what's cached is stale, and the
        listeners hear once the burst is over."""
        self.showing = None
        self.settle()

    def settled(self) -> None:
        """The burst is over: sample the clocks that need it, once, then tell everyone."""
        if self.manager is None:
            return
        if self.resample:
            for p in self.all():
                if p.props.player_instance in self.resample:
                    self.position(p, ask=True)
            self.resample.clear()
            if self.keep_clock:
                self.save_clock()
        for fn in list(self.listeners):
            fn()

    def on_appeared(self, _manager, name):
        self.manage(name, new=True)

    def manage(self, name, new: bool):
        """new: it appeared while we were running. One that shows up already playing
        (a player just launched with a file) counts as starting to play."""
        try:
            player = Playerctl.Player.new_from_name(name)
        except GLib.Error:
            return
        self.listen(player, "playback-status", self.on_status)
        self.listen(player, "metadata", self.on_metadata)
        self.listen(player, "seeked", self.on_seeked)
        self.manager.manage_player(player)
        if player.props.playback_status == PLAYING:
            self.started[player.props.player_instance] = time.monotonic()
            if new:
                self.choose(player.props.player_instance, notify=False)
        self.changed()

    def all(self) -> list:
        return list(self.manager.props.players) if self.manager else []

    def shown(self) -> list:
        """The players with something to show: a track, playing or paused. Only
        these can be picked. Browsers and Electron apps keep a player registered
        while nothing plays (Ferdium's sits Stopped with no track): picking that
        would leave nothing in the bar and no tabs to pick another with."""
        if self.showing is None:
            self.showing = [p for p in self.all() if self.showable(p)]
        return self.showing

    def showable(self, player) -> bool:
        try:
            return player.props.playback_status in (PLAYING, PAUSED) and bool(self.track(player)["title"])
        except GLib.Error:
            return False

    def hidden(self) -> list[dict]:
        """What the players' apps are playing beyond what their endpoints describe,
        as {key, title, app, owner}: one per running output stream of an endpoint's
        process (or its helpers) that the endpoint isn't describing. None of it can
        be controlled from here; owner is the endpoint's instance.

        Which stream an endpoint describes: the one named after its track. If none
        is, and it's playing, the newest: the apps that front one source of several
        front the one that most recently started."""
        if not self.streams or not self.streams.items:
            return []
        by_pid = {}
        for p in self.all():
            pid = endpoint_pid(p)
            if pid:
                by_pid.setdefault(pid, []).append(p)
        out = []
        for pid, endpoints in by_pid.items():
            mine = sorted((s for s in self.streams.items if descends(s["pid"], pid)),
                          key=lambda s: s["serial"])
            suffix = ""
            for p in endpoints:
                if not mine or not self.showable(p):
                    continue
                title = self.track(p)["title"]
                said = [s for s in mine if same_source(s["name"], title)]
                if said:
                    mine.remove(said[0])
                    suffix = suffix or wrapping(said[0]["name"], title)
                elif p.props.playback_status == PLAYING:
                    mine.pop()
            owner = endpoints[0]
            for s in mine:
                out.append({"key": f"stream:{s['serial']}", "title": stream_title(s["name"], suffix),
                            "app": identity(owner), "owner": owner.props.player_instance})
        return out

    def position(self, player, ask: bool = False, reported: float | None = None) -> float | None:
        """Seconds into the track, or None if the player can't say.

        Mostly our own clock: the last position the player gave, counted on while it
        plays. The player is asked (get_position: a blocking round trip to the app,
        since Position isn't in the property cache) when `ask` says so (a play, pause
        or track change just settled), when `reported` brings a position (its Seeked
        signal), when its play state differs from the clock's, and otherwise at most
        every SAMPLE_EVERY, to catch what no signal tells: a drift, or Firefox/Zen
        stopping to report. They sometimes do (after a replay, or a pause and resume):
        Position stands still, usually at 0, while the video plays on. Once a playing
        player's position has stood still for FROZEN_AFTER, keep time ourselves from
        the last position it did report, until it moves again.
        The bar feed samples this on every play/pause and track change and keeps
        it in CLOCK, so a Players started later picks up where it stands."""
        info = self.track(player)
        if self.clocks is None:
            self.load_clock()
        instance = player.props.player_instance
        playing = player.props.playback_status == PLAYING
        now = time.time()
        length = info["length"]
        key = f"{info['title']}\n{info['url']}"
        c = self.clocks.get(instance)
        if c and c.get("key") == key and not ask and reported is None and playing == c["playing"] \
                and now < c.get("ask_at", 0.0):
            if c["rep"] is None and not length:
                return None
            pos = c["pos"] + (now - c["at"] if playing else 0)
            return min(pos, length) if length else pos
        if reported is None:
            try:
                reported = player.get_position() / 1e6
            except GLib.Error:
                reported = None
        if not c or c.get("key") != key:  # a new track: start fresh
            c = {"key": key, "pos": reported or 0.0, "at": now, "playing": playing,
                 "rep": reported, "rep_at": now, "lost": False}
        estimate = c["pos"] + (now - c["at"] if c["playing"] else 0)
        moved = reported is not None and (c["rep"] is None or abs(reported - c["rep"]) > 0.05)
        again = SAMPLE_EVERY
        if playing and not c["playing"] and length and c["pos"] >= length - 2:
            pos = 0.0  # played again from the end
            c.update(rep=reported, rep_at=now, lost=False)
        elif reported is None:
            if not length:
                return None
            pos = estimate
        elif moved and reported < 0.5 and estimate > 2:
            # dropped to 0 from well into the track: that's Firefox losing track
            # (a real jump back to the start shows itself by counting up from there)
            c.update(rep=reported, rep_at=now, lost=True)
            pos = estimate
            again = RECHECK
        elif moved:
            c.update(rep=reported, rep_at=now, lost=False)
            pos = reported
        else:
            if playing and c["playing"] and not c["lost"] and now - c["rep_at"] > FROZEN_AFTER:
                c["lost"] = True  # it's been playing all along: count from when it last moved
                estimate = c["rep"] + (now - c["rep_at"])
            pos = estimate if c["lost"] else reported
        if length:
            pos = min(pos, length)
        c.update(pos=pos, at=now, playing=playing, ask_at=now + again)
        self.clocks[instance] = c
        return pos

    def load_clock(self) -> None:
        """CLOCK, less the players that are gone (their names carry PIDs: they'd pile up)."""
        try:
            saved = json.loads(CLOCK.read_text())
        except (OSError, ValueError):
            saved = {}
        here = {p.props.player_instance for p in self.all()}
        self.clocks = {k: v for k, v in saved.items() if k in here}

    def save_clock(self) -> None:
        try:
            CLOCK.write_text(json.dumps(self.clocks or {}))
        except OSError:
            pass

    def seeked(self, player, pos: float):
        """We just asked the player to go to pos: our clock goes there too, in case
        the player still isn't reporting, and is trusted over it for a while (it
        reports the old spot for a moment)."""
        c = (self.clocks or {}).get(player.props.player_instance)
        if c:
            c.update(pos=pos, at=time.time(), ask_at=time.time() + SAMPLE_EVERY)

    def on_seeked(self, player, position):
        """The player says it jumped: that position is the clock's, as if asked."""
        self.position(player, reported=position / 1e6)
        if self.keep_clock:
            self.save_clock()
        self.changed()

    def track(self, player) -> dict:
        """track(), with what the player has since forgotten filled back in, kept until
        its metadata changes. Firefox/Zen drop mpris:artUrl and mpris:length from a
        track's metadata (after a pause and resume, say), so remember them per track.
        The memory is a runtime file: the bar feed is always running, so a Players
        started later still knows."""
        instance = player.props.player_instance
        info = self.tracks.get(instance)
        if info is None:
            info = self.tracks[instance] = self.remembered(instance, track(player))
        return info

    def remembered(self, instance: str, info: dict) -> dict:
        key = f"{info['title']}\n{info['url']}"
        if not self.known_loaded:
            try:
                saved = json.loads(KNOWN.read_text())
            except (OSError, ValueError):
                saved = {}
            here = {p.props.player_instance for p in self.all()}
            self.known = {k: v for k, v in saved.items() if k in here}
            self.known_loaded = True
        seen = self.known.get(instance, {})
        if seen.get("key") != key:
            seen = {"key": key}
        before = dict(seen)
        for field in ("art", "length"):
            if info[field]:
                seen[field] = info[field]
            elif seen.get(field):
                info[field] = seen[field]
        if not info["art"]:
            info["art"] = youtube_thumb(info["url"])
        if seen != before or instance not in self.known:
            self.known[instance] = seen
            self.save_known()
        return info

    def save_known(self) -> None:
        try:
            KNOWN.write_text(json.dumps(self.known))
        except OSError:
            pass

    def current(self):
        players = self.shown()
        for p in players:
            if p.props.player_instance == self.chosen:
                return p
        if not players:
            return None
        # chosen one is gone or has nothing to show any more (stopped, its tab
        # closed): the most recently started, preferring one that's playing
        best = max(players, key=lambda p: (p.props.playback_status == PLAYING,
                                           self.started.get(p.props.player_instance, 0)))
        self.choose(best.props.player_instance, notify=False)
        return best

    def choose(self, instance: str, notify: bool = True):
        if instance == self.chosen:
            return
        self.chosen = instance
        try:
            CHOICE.write_text(instance)
        except OSError:
            pass
        if notify:
            self.settle()

    def on_metadata(self, player, _meta):
        instance = player.props.player_instance
        self.tracks.pop(instance, None)
        self.resample.add(instance)
        self.changed()

    def on_status(self, player, status):
        instance = player.props.player_instance
        self.resample.add(instance)
        if status == PLAYING:
            self.started[instance] = time.monotonic()
            self.choose(instance, notify=False)
        self.changed()

    def on_vanished(self, _manager, player):
        instance = player.props.player_instance
        self.started.pop(instance, None)
        self.tracks.pop(instance, None)
        self.resample.discard(instance)
        self.handlers = [(obj, h) for obj, h in self.handlers if obj is not player]
        forget(instance)
        if self.known.pop(instance, None) is not None:
            self.save_known()
        if self.clocks and self.clocks.pop(instance, None) is not None and self.keep_clock:
            self.save_clock()
        self.changed()

    def on_choice_file(self, *_):
        instance = read_choice()
        if instance and instance != self.chosen and any(
                p.props.player_instance == instance for p in self.shown()):
            self.chosen = instance
            self.changed()
