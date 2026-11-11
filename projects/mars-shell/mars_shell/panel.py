"""What a panel is to the host.

A panel subclasses Panel and fills in build() and, if it needs them, on_show(),
on_hide() and on_key(). The host builds it on the first open and shows and hides it after
that. Everything heavy it holds while open (rows, textures, timers) is let go in on_hide().

Panels stay built: measured, a built-but-hidden panel costs ~1 MB, and rebuilding one
isn't free of leaks (signal handlers that capture widgets or self make cycles through
GTK that Python's gc can't see, so a destroyed panel can stay in memory). A panel whose
hidden state is still heavy can set unload_after; MARS_SHELL_DEBUG=1 then reports, half
a second after each unload, whether it really went.
"""

from gi.repository import Gdk, GLib, Gtk

from .shared.frost import Frost


class Panel:
    name = ""               # its layer is mars-<name>; `mars-shell toggle <name>` opens it
    css = ""                # scoped to its window by the host (css.py)
    unload_after = None     # s closed before the host unloads it; None: stays built
    # leave through self.presence before unmapping; False unmaps at once, for a panel whose
    # layer Hyprland fades out whole (a frosted sheet: it goes with its frost)
    animate_leave = True
    # a sheet over the whole screen, frosted: shared.frost under its own (clear) layer
    frosted = False
    # popover() sets it: puts the card under the bar icon that opens it (each open, once
    # the panel's on_show has filled it in, so it's measured at the width it opens at)
    hang = None

    def __init__(self, host):
        self.host = host
        self.win: Gtk.Window | None = None
        self.presence = None  # shared.motion.Presence around the card, if it animates
        self.frost = None     # shared.frost.Frost under it, if frosted
        self.built = False
        self.shown = False
        self.timers: list[int] = []

    # ── for subclasses ──

    def build(self) -> None:
        """Create self.win (shared.window.layer_window) and its contents, hidden."""
        raise NotImplementedError

    def on_show(self, args: list[str]) -> None:
        """Before it appears: read fresh data, start refresh timers (self.every)."""

    def on_preload(self) -> None:
        """Built at the host's startup (host.PRELOAD): warm up whatever its first show would
        otherwise pay for (fonts, a first frame)."""

    def on_left(self) -> None:
        """Its exit animation is over and nothing shows, but it's still mapped: the moment
        to reset a list view, which recycles its rows only while it has a viewport."""

    def on_hide(self) -> None:
        """Once it's gone (unmapped): drop what only an open panel needs."""

    def on_key(self, name: str, state: Gdk.ModifierType) -> bool:
        """A key press while open. True if handled; an Escape left unhandled closes the
        panel (so a panel can take Escape to step back a page first)."""
        return False

    def on_command(self, args: list[str]) -> None:
        """`mars-shell send <name> ARGS...`: a panel that acts on commands (the OSD's
        "volume up") does it here, and shows itself if it wants to."""

    def every(self, ms: int, fn) -> None:
        """Call fn every ms while the panel is open (stops on hide; fn's return is ignored)."""
        def tick():
            fn()
            return GLib.SOURCE_CONTINUE
        self.timers.append(GLib.timeout_add(ms, tick))

    def once(self, ms: int, fn) -> None:
        """Call fn once after ms, unless the panel closes first."""
        def tick():
            self.timers.remove(source)
            fn()
            return GLib.SOURCE_REMOVE
        source = GLib.timeout_add(ms, tick)
        self.timers.append(source)

    # ── driven by the host ──

    def ensure_built(self) -> None:
        """Build it now (hidden), if it isn't yet: the host does this at startup for a
        panel in PRELOAD, so even its first show is instant."""
        if self.built:
            return
        self.build()
        keys = Gtk.EventControllerKey(propagation_phase=Gtk.PropagationPhase.CAPTURE)
        keys.connect("key-pressed", self._on_key)
        self.win.add_controller(keys)
        self.built = True

    def show(self, args: list[str] = ()) -> None:
        self.ensure_built()
        reopening = self.shown  # e.g. `open` while open: just refresh
        self.shown = True
        if not reopening:
            self.on_show(list(args))
            if self.hang is not None:
                self.hang()
        if self.frosted:
            if self.frost is None:
                self.frost = Frost(self.host)
            self.frost.show(self.win)
        else:
            self.win.present()
        if self.presence and not reopening:
            self.presence.enter()
        self.host.opened(self)

    def hide(self, then=None) -> None:
        """Take it away (its exit animation, then unmap), then run `then`."""
        if not self.shown:
            return
        self.shown = False
        for source in self.timers:
            GLib.source_remove(source)
        self.timers.clear()
        if self.frost is not None:
            self.frost.hide()

        def gone():
            if self.shown:  # reopened during the exit
                return
            self.on_left()
            self.win.set_visible(False)
            self.on_hide()
            self.host.closed(self)
            if then:
                then()

        if self.presence and self.animate_leave:
            self.presence.leave(gone)
        else:
            gone()

    def toggle(self, args: list[str] = ()) -> None:
        self.hide() if self.shown else self.show(args)

    def unload(self) -> None:
        """Destroy its windows and let go of everything it built; the host makes a fresh one
        on the next open. Clearing its attributes matters: signal handlers are closures over
        self, held on the GTK side where Python's gc can't see the cycle, so self -> widget
        -> handler -> self would otherwise keep it all alive."""
        if self.win is not None:
            self.win.destroy()
        if self.frost is not None:
            self.frost.destroy()
        self.__dict__.clear()
        self.built = self.shown = False

    def _on_key(self, _ctrl, keyval, _code, state) -> bool:
        name = Gdk.keyval_name(keyval) or ""
        if self.on_key(name, state):
            return True
        if name == "Escape":
            self.hide()
            return True
        return False
