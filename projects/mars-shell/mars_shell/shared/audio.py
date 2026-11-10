"""One WirePlumber client for the host: the default output and input, the devices to
choose from, the apps playing, their volumes and mutes, and word of every change. No
GTK; the Sound panel and the OSD both use it, from the main thread (Wp objects aren't
thread-safe).

It's the library WirePlumber's own tools use (the `Wp` typelib), in-process: the default
nodes come from its default-nodes-api, volumes from its mixer-api on the cubic scale
(wpctl's, so the OSD's numbers don't move), and the nodes from an object manager.
Nothing polls: WirePlumber says when a default changes (default-nodes-api "changed"),
a volume or mute (mixer-api "changed"), a node or device comes or goes (the object
manager), a stream starts or stops (a node's "state-changed"), or a port is plugged in
(a device's "params-changed" for its routes). Those reach watch()ers in one idle call
per burst; with nobody watching (no panel open) they stop at a flag.

Lazy: nothing connects until something asks (the first volume key, or opening the
panel), then it stays: connecting is ~10 ms, and a key press after that costs no
subprocess at all. If PipeWire or the typelib isn't there, ready stays False and
when_ready() runs the fallback (the OSD's wpctl).

A volume set here reaches PipeWire asynchronously, and mixer-api only knows the new
value once PipeWire echoes it back; what was set is remembered until then (PENDING_S),
so a key held down steps from where the last press put it, not from a stale level.
"""

import sys
import time

from gi.repository import GLib, GObject

from .audio_endpoints import CLASS_OF, Endpoint, endpoint, unique

CUBIC = 1               # mixer-api's "scale": wpctl's cubic volume
NONE = 0xFFFFFFFF       # SPA_ID_INVALID: no default node
CONNECT_MS = 1500       # waiting longer than this for PipeWire, callers fall back
RETRY_S = 5             # after a failed connect, don't try again for this long
PENDING_S = 0.5         # a set volume's echo should be back well within this
MODULES = ("libwireplumber-module-default-nodes-api", "libwireplumber-module-mixer-api")

Wp = None  # the typelib, imported on the first connect (it loads libpipewire)


def log(msg: str) -> None:
    print(f"mars-shell: audio: {msg}", file=sys.stderr, flush=True)


def interest(gtype, **pw_props):
    i = Wp.ObjectInterest.new_type(gtype)
    for key, value in pw_props.items():
        i.add_constraint(Wp.ConstraintType.PW_PROPERTY, key.replace("_", "."), Wp.ConstraintVerb.EQUALS,
                         GLib.Variant("s", value))
    return i


class Audio:
    _shared = None

    @classmethod
    def shared(cls) -> "Audio":
        """The host's one client (made, not connected, on first ask)."""
        if cls._shared is None:
            cls._shared = cls()
        return cls._shared

    def __init__(self):
        self.ready = False
        self.connecting = False
        self.failed_at = 0.0
        self.core = self.om = self.defaults = self.mixer = None
        self.loading = 0
        self.handlers = []       # (object, handler id) on long-lived objects, for teardown
        self.waiting = []        # (then, otherwise) asked for while connecting
        self.watchers = []
        self.flush_id = 0
        self.pending = {}        # node id -> {"volume"/"mute": value, "until": t}

    # ── connecting ──

    def start(self) -> None:
        global Wp
        if self.ready or self.connecting or time.monotonic() - self.failed_at < RETRY_S:
            return
        try:
            if Wp is None:
                import gi
                gi.require_version("Wp", "0.5")
                from gi.repository import Wp as wp
                wp.init(wp.InitFlags.PIPEWIRE | wp.InitFlags.SPA_TYPES)
                Wp = wp
            self.core = Wp.Core.new(None, None, None)
            if not self.core.connect():  # (Wp.Core.connect: to PipeWire, not a signal)
                raise RuntimeError("PipeWire isn't running")
        except (ImportError, ValueError, RuntimeError, GLib.Error) as e:
            self.fail(f"no WirePlumber client: {e}")
            return
        self.connecting = True
        self.hook(self.core, "disconnected", lambda *_: self.lost())
        self.loading = len(MODULES) + 1  # the modules, and the object manager's first fill
        for module in MODULES:
            self.core.load_component(module, "module", None, None, None, self.loaded, module)
        self.om = Wp.ObjectManager.new()
        for kind in ("sink", "source", "stream"):
            self.om.add_interest_full(interest(Wp.Node, media_class=CLASS_OF[kind]))
        self.om.add_interest_full(interest(Wp.Device, media_class="Audio/Device"))
        self.om.request_object_features(Wp.Node, Wp.ProxyFeatures.PROXY_FEATURE_BOUND
                                        | Wp.ProxyFeatures.PIPEWIRE_OBJECT_FEATURE_INFO)
        self.om.request_object_features(Wp.Device, Wp.ProxyFeatures.PROXY_FEATURE_BOUND
                                        | Wp.ProxyFeatures.PIPEWIRE_OBJECT_FEATURE_INFO
                                        | Wp.ProxyFeatures.PIPEWIRE_OBJECT_FEATURE_PARAM_ROUTE)
        self.hook(self.om, "installed", lambda *_: self.step())
        self.hook(self.om, "object-added", self.on_added)
        self.hook(self.om, "objects-changed", lambda *_: self.changed())
        self.core.install_object_manager(self.om)
        GLib.timeout_add(CONNECT_MS, self.too_slow)

    def hook(self, obj, signal: str, fn) -> None:
        self.handlers.append((obj, GObject.Object.connect(obj, signal, fn)))

    def loaded(self, core, result, module) -> None:
        try:
            core.load_component_finish(result)
        except GLib.Error as e:
            self.fail(f"loading {module}: {e.message}")
            return
        self.step()

    def step(self) -> None:
        """One of the modules or the object manager is there; when all are, it's ready."""
        if not self.connecting:
            return
        self.loading -= 1
        if self.loading:
            return
        self.defaults = Wp.Plugin.find(self.core, "default-nodes-api")
        self.mixer = Wp.Plugin.find(self.core, "mixer-api")
        if self.defaults is None or self.mixer is None:
            self.fail("WirePlumber's default-nodes or mixer API is missing")
            return
        self.mixer.set_property("scale", CUBIC)
        self.hook(self.defaults, "changed", lambda *_: self.changed())
        self.hook(self.mixer, "changed", lambda _m, node_id: self.on_volume(node_id))
        self.connecting, self.ready = False, True
        waiting, self.waiting = self.waiting, []
        for then, _otherwise in waiting:
            then()
        self.changed()

    def too_slow(self) -> bool:
        if self.connecting:  # keep connecting, but don't keep a key press waiting
            waiting, self.waiting = self.waiting, []
            for _then, otherwise in waiting:
                if otherwise:
                    otherwise()
        return GLib.SOURCE_REMOVE

    def fail(self, why: str) -> None:
        log(why)
        self.failed_at = time.monotonic()
        self.teardown()
        waiting, self.waiting = self.waiting, []
        for _then, otherwise in waiting:
            if otherwise:
                otherwise()

    def lost(self) -> None:
        """PipeWire went away (restarted): start over on the next ask, or now if a panel
        is watching."""
        log("PipeWire disconnected")
        GLib.idle_add(self.restart)

    def restart(self) -> bool:
        self.teardown()
        if self.watchers:
            GLib.timeout_add(1000, lambda: self.start() and False)
        self.changed()
        return GLib.SOURCE_REMOVE

    def teardown(self) -> None:
        for obj, handler in self.handlers:
            if GObject.signal_handler_is_connected(obj, handler):
                GObject.signal_handler_disconnect(obj, handler)
        self.handlers.clear()
        core, self.core = self.core, None
        self.om = self.defaults = self.mixer = None
        if core is not None:
            core.disconnect()  # (Wp.Core.disconnect: from PipeWire)
            # its objects finish deactivating from the main loop, and need it till then
            GLib.timeout_add(500, lambda: core and False)
        self.ready = self.connecting = False
        self.pending.clear()

    def when_ready(self, then, otherwise=None) -> None:
        """then() once connected (now, if it is); otherwise() if it can't be, soon."""
        if self.ready:
            then()
            return
        self.start()
        if self.ready:
            then()
        elif self.connecting:
            self.waiting.append((then, otherwise))
        elif otherwise:
            otherwise()

    # ── changes ──

    def watch(self, fn) -> None:
        """fn() after each burst of changes, until unwatch(fn)."""
        if fn not in self.watchers:
            self.watchers.append(fn)

    def unwatch(self, fn) -> None:
        if fn in self.watchers:
            self.watchers.remove(fn)

    def changed(self) -> None:
        if self.watchers and not self.flush_id:
            self.flush_id = GLib.idle_add(self.flush)

    def flush(self) -> bool:
        self.flush_id = 0
        for fn in list(self.watchers):
            fn()
        return GLib.SOURCE_REMOVE

    def on_added(self, _om, obj) -> None:
        # (handlers on an object go with it, so these aren't tracked for teardown)
        if isinstance(obj, Wp.Node):
            GObject.Object.connect(obj, "state-changed", lambda *_: self.changed())
        elif isinstance(obj, Wp.Device):
            GObject.Object.connect(obj, "params-changed", lambda *_: self.changed())

    def on_volume(self, node_id: int) -> None:
        mine = self.pending.get(node_id)
        if mine:  # our own set coming back: settled once everything we set has arrived
            now = self.mixer_level(node_id)
            if now and all(abs(now[k] - v) < 1e-3 if k == "volume" else now[k] == v
                           for k, v in mine.items() if k != "until"):
                del self.pending[node_id]
        self.changed()

    # ── reading ──

    def default_id(self, kind: str) -> int | None:
        if not self.ready:
            return None
        node_id = self.defaults.emit("get-default-node", CLASS_OF[kind])
        return None if node_id in (None, 0, NONE) else node_id

    def mixer_level(self, node_id: int) -> dict | None:
        v = self.mixer.emit("get-volume", node_id) if self.ready else None
        return v.unpack() if v is not None else None

    def volume(self, node_id: int) -> tuple[float, bool]:
        """(volume, muted) of a node, counting what we set that hasn't come back yet."""
        level = self.mixer_level(node_id) or {}
        vol, muted = float(level.get("volume", 0.0)), bool(level.get("mute", False))
        mine = self.pending.get(node_id)
        if mine:
            if mine["until"] < time.monotonic():
                del self.pending[node_id]
            else:
                vol, muted = mine.get("volume", vol), mine.get("mute", muted)
        return vol, muted

    def endpoints(self, kind: str) -> list[Endpoint]:
        """The outputs, inputs or playing apps, oldest first, with their volumes. Outputs
        and inputs that aren't there to pick are left out, unless one is the default."""
        if not self.ready:
            return []
        nodes, devices = [], {}
        self.om.new_filtered_iterator_full(interest(Wp.Node, media_class=CLASS_OF[kind])).foreach(nodes.append)
        self.om.new_filtered_iterator_full(interest(Wp.Device)).foreach(
            lambda d: devices.__setitem__(d.get_bound_id(), d))
        default = self.default_id(kind) if kind != "stream" else None
        out = []
        for node in sorted(nodes, key=lambda n: n.get_bound_id()):
            if kind == "stream" and node.get_state()[0] != Wp.NodeState.RUNNING:
                continue  # an app with its stream open but not playing
            dev_id = node.get_property("properties").get("device.id")
            e = endpoint(kind, node, devices.get(int(dev_id)) if dev_id and dev_id.isdigit() else None)
            if e.offered or e.id == default:
                e.volume, e.muted = self.volume(e.id)
                out.append(e)
        if kind != "stream":
            unique(out)
        return out

    # ── changing ──

    def set_volume(self, node_id: int, volume: float | None = None, mute: bool | None = None) -> None:
        if not self.ready:
            return
        change = {}
        if volume is not None:
            change["volume"] = GLib.Variant("d", max(0.0, volume))
        if mute is not None:
            change["mute"] = GLib.Variant("b", mute)
        if not change or not self.mixer.emit("set-volume", node_id, GLib.Variant("a{sv}", change)):
            return
        mine = self.pending.setdefault(node_id, {})
        mine.update({k: v.unpack() for k, v in change.items()})
        mine["until"] = time.monotonic() + PENDING_S
        self.changed()

    def set_default(self, kind: str, name: str) -> None:
        """Make the node called name the default output or input (what wpctl set-default
        does: WirePlumber remembers it, and comes back to it when it's plugged in again)."""
        if self.ready:
            self.defaults.emit("set-default-configured-node-name", CLASS_OF[kind], name)

    # ── the OSD's mixer: the default output ("sink") or input ("source") ──

    def level(self, kind: str) -> tuple[float, bool]:
        node_id = self.default_id(kind)
        return self.volume(node_id) if node_id is not None else (0.0, False)

    def nudge(self, kind: str, delta: float) -> None:
        """Up or down by delta, kept within 0..1 (wpctl set-volume -l 1.0 N%+)."""
        node_id = self.default_id(kind)
        if node_id is not None:
            vol, _ = self.volume(node_id)
            self.set_volume(node_id, volume=min(1.0, max(0.0, vol + delta)))

    def set_level(self, kind: str, value: float) -> None:
        node_id = self.default_id(kind)
        if node_id is not None:
            self.set_volume(node_id, volume=value)

    def set_muted(self, kind: str, muted: bool | None) -> None:
        """muted None toggles it."""
        node_id = self.default_id(kind)
        if node_id is not None:
            if muted is None:
                muted = not self.volume(node_id)[1]
            self.set_volume(node_id, mute=muted)
