"""The bar: one per monitor, along the top, in the host (it replaced waybar).

  [logo] [claude] [clock] [♪ title]        [workspaces]        [rec] [vpn] [wifi] [vol] [bt] [cpu] [battery]

Everything in it follows events (sources.py, shared/hypr.py, shared/audio.py, the media
players): nothing polls. The panels it opens are in this process, so a click opens one
in a frame, hanging under the icon that opened it (icon_span(), for popover()).
"""

import os
import threading
import time

from gi.repository import Gdk, Gio, GLib, Gtk
from gi.repository import Gtk4LayerShell as LayerShell

from mars_shell.panel import Panel
from mars_shell.panels.claude.bar import CSS as CLAUDE_CSS, Feed as ClaudeFeed, Indicator as ClaudeIndicator
from mars_shell.panels.inbox.bar import CSS as INBOX_CSS, Feed as InboxFeed, Indicator as InboxIndicator
from mars_shell.panels.media.bar import bar_label
from mars_shell.panels.media.common import GLYPH as GLYPH_MEDIA, control
from mars_shell.panels.media.players import PAUSED, PLAYING, Players, coalesced, identity
from mars_shell.panels.power.system import cpu_temp
from mars_shell.shared.audio import Audio
from mars_shell.shared.marquee import Marquee
from mars_shell.shared.motion import Nudge
from mars_shell.shared.tokens import (CAPTION, FONT_MONO, HOVER_BARE, PILL, SECONDARY, SLIDE_MS, SMALL, STATE_MS,
                                      TERTIARY_ALPHA)
from mars_shell.shared.window import BAR_HEIGHT as HEIGHT, layer_window

from mars_shell.shared import hypr
from mars_shell.shared.glyphs import (GLYPH_BT, GLYPH_BT_OFF, GLYPH_BT_ON, GLYPH_HOTSPOT, GLYPH_MUTED,
                                      GLYPH_WIFI, GLYPH_WIFI_OFF, GLYPH_WIFI_WAIT, GLYPHS_VOLUME)
from mars_shell.shared.spawn import launch

from .sources import Battery, Bluetooth, Network, Recording, Vpn, log
from .swipe import Swipes
from .workspaces import Workspaces

GLYPH_LOGO = "\ue70f"
GLYPH_CPU = "\U000F035B"
GLYPH_RECORDING = "\U000F044A"
# the clock: the date, then the time, plain; a click opens the calendar
CLOCK_TIME = "%H:%M"
CLOCK_DATE = "%a %-d %b"
TITLE_WIDTH = 240  # px the song title may take before it scrolls
# workspace -> its label (ws 1 is home; the rest count from 1), and the ones always there
LABELS = {1: "\uf405", **{i: str(i - 1) for i in range(2, 11)}}
LABEL_OTHER = "\uea71"
PERSISTENT = range(1, 6)
SWIPE_CHECK_MS = 200  # after a swipe, read the workspaces again (in case ours and Hyprland's differ)
HYPR_EVENTS = {"connected", "workspace", "workspacev2", "focusedmon", "focusedmonv2", "createworkspace",
               "createworkspacev2", "destroyworkspace", "destroyworkspacev2", "moveworkspace", "moveworkspacev2",
               "renameworkspace", "openwindow", "closewindow", "movewindow", "movewindowv2", "monitoradded",
               "monitoraddedv2", "monitorremoved", "monitorremovedv2"}

CSS = f"""
window {{ background-color: @bg; }}
.bar {{ min-height: {HEIGHT}px; font-size: {SECONDARY}px; }}
.bar > .start {{ margin-left: 15px; }}
.bar > .end {{ margin-right: 15px; }}
.module {{ border-radius: {SMALL}px; min-height: 22px; transition: background-color {STATE_MS}ms; }}
.module:hover {{ background-color: alpha(@fg, {HOVER_BARE}); }}
.module .glyph {{ font-size: {SECONDARY}px; min-width: 0; color: @fg; }}
.status {{ min-width: 24px; padding: 0 2px; }}
.logo {{ padding: 0 4px; }}
.logo .glyph {{ font-size: 18px; }}
.clock {{ padding: 0 6px; }}
.media {{ padding: 0 4px; }}  /* the same 16px between every item on the left */
.media.paused {{ opacity: {TERTIARY_ALPHA + 0.05}; }}
.media .glyph {{ margin-right: 6px; }}
.vpn.off .glyph {{ color: alpha(@fg, {TERTIARY_ALPHA}); }}
.vpn.wait .glyph {{ color: @yellow; }}
.vpn.blocked .glyph {{ color: @red; }}
.battery .num {{ margin-left: 4px; }}
.battery {{ padding: 0 4px; margin-left: 4px; }}  /* no fixed slot: the icons' gap before it */
.battery.warning .glyph, .battery.warning .num {{ color: @yellow; }}
.battery.critical .glyph, .battery.critical .num {{ color: @red; }}
.recording {{
  background-color: @red; border-radius: {PILL}px; padding: 0 9px; margin: 0 6px; min-height: 22px;
  font-weight: bold;
}}
.recording:hover {{ background-color: shade(@red, 1.1); }}
.recording label {{ color: @bg; font-family: {FONT_MONO}; font-size: {SECONDARY}px; }}
.recording .glyph {{ transition: opacity {STATE_MS * 4}ms; }}
.recording .glyph.beat {{ opacity: 0.45; }}
.workspaces {{ font-family: {FONT_MONO}; font-size: {SECONDARY}px; }}
.tip {{ font-size: {CAPTION}px; }}
""" + CLAUDE_CSS + INBOX_CSS

class Module(Gtk.Box):
    """A clickable part of the bar: a glyph (which pops when it changes), or a widget that
    draws one (icon), maybe a number or text after it. Left, middle and right clicks and the
    scroll wheel go to the callbacks."""

    def __init__(self, name: str, glyph: str = "", *, icon: Gtk.Widget | None = None, text: bool = False,
                 status: bool = True, click=None, middle=None, right=None, scroll=None):
        # hexpand=False, set: the glyph expands inside its slot (centred in it), and that
        # mustn't spread up to the module, which would then take the bar's spare room
        super().__init__(css_classes=["module", name] + (["status"] if status else []), valign=Gtk.Align.CENTER,
                         hexpand=False)
        self.label = icon or Gtk.Label(label=glyph, css_classes=["glyph"], hexpand=True)
        self.nudge = Nudge(self.label, hexpand=True)  # (the label's own doesn't reach through Nudge)
        self.append(self.nudge)
        self.text = Gtk.Label(css_classes=["num"]) if text else None
        if self.text:
            self.append(self.text)
        self.glyph = glyph or None
        self.state = set()
        self.calls = {1: click, 2: middle, 3: right}
        if any(self.calls.values()):
            press = Gtk.GestureClick(button=0)
            press.connect("released", self.on_click)
            self.add_controller(press)
            self.set_cursor(Gdk.Cursor.new_from_name("pointer"))
        if scroll:
            wheel = Gtk.EventControllerScroll(
                flags=Gtk.EventControllerScrollFlags.VERTICAL | Gtk.EventControllerScrollFlags.DISCRETE)
            wheel.connect("scroll", lambda _c, _dx, dy: (scroll(1 if dy > 0 else -1), True)[1] if dy else False)
            self.add_controller(wheel)

    def on_click(self, gesture, _n, _x, _y):
        fn = self.calls.get(gesture.get_current_button())
        if fn:
            fn()

    def set(self, glyph: str | None, tooltip: str = "", state=(), text: str | None = None) -> None:
        """glyph None: as it is (an icon module draws its own)."""
        if glyph is not None and glyph != self.glyph:
            if self.glyph is not None and self.get_mapped():
                self.nudge.pop()
            self.glyph = glyph
            self.label.set_label(glyph)
        if self.text is not None and text is not None and self.text.get_label() != text:
            self.text.set_label(text)
        if (self.get_tooltip_text() or "") != tooltip:
            self.set_tooltip_text(tooltip or None)
        state = set(state)
        for cls in self.state - state:
            self.remove_css_class(cls)
        for cls in state - self.state:
            self.add_css_class(cls)
        self.state = state


class Bar:
    """The bar on one monitor: its window and parts. BarPanel fills them in."""

    def __init__(self, panel: "BarPanel", monitor: Gdk.Monitor):
        self.panel, self.monitor = panel, monitor
        win = self.win = layer_window(panel.host, "bar", layer="top", keyboard="none", anchors="tlr")
        LayerShell.set_monitor(win, monitor)
        LayerShell.set_exclusive_zone(win, HEIGHT)
        root = Gtk.CenterBox(css_classes=["bar"])
        win.set_child(root)
        host = panel.host

        start = Gtk.Box(css_classes=["start"], spacing=6)
        self.logo = Module("logo", GLYPH_LOGO, status=False,
                           click=lambda: host.dispatch(["toggle", "notifications"]))
        self.logo.set_tooltip_text("Notifications")
        start.append(self.logo)
        self.claude = ClaudeIndicator(host, panel.claude)
        start.append(self.claude.reveal)
        self.date = Gtk.Label()
        self.clock = Gtk.Label(css_classes=["num"])  # tabular: only the time changes
        clock = Gtk.Box(css_classes=["module", "clock"], valign=Gtk.Align.CENTER, spacing=6)
        clock.append(self.date)
        clock.append(self.clock)
        press = Gtk.GestureClick()
        press.connect("released", lambda *_: host.dispatch(["toggle", "calendar"]))
        clock.add_controller(press)
        clock.set_cursor(Gdk.Cursor.new_from_name("pointer"))
        self.clock_module = clock
        start.append(clock)

        self.title = Marquee(TITLE_WIDTH)
        media = self.media = Gtk.Box(css_classes=["module", "media"], valign=Gtk.Align.CENTER)
        media.append(Gtk.Label(label=GLYPH_MEDIA, css_classes=["glyph"]))
        media.append(self.title)
        press = Gtk.GestureClick(button=0)
        press.connect("released", panel.on_media_click)
        media.add_controller(press)
        wheel = Gtk.EventControllerScroll(
            flags=Gtk.EventControllerScrollFlags.VERTICAL | Gtk.EventControllerScrollFlags.DISCRETE)
        wheel.connect("scroll", lambda _c, _dx, dy: panel.media_control("next" if dy > 0 else "previous") or True)
        media.add_controller(wheel)
        media.set_cursor(Gdk.Cursor.new_from_name("pointer"))
        self.media_reveal = Gtk.Revealer(child=media, transition_type=Gtk.RevealerTransitionType.SLIDE_RIGHT,
                                         transition_duration=SLIDE_MS)
        start.append(self.media_reveal)
        root.set_start_widget(start)

        self.workspaces = Workspaces(panel.pick_workspace, panel.bg_color)
        root.set_center_widget(self.workspaces)

        end = Gtk.Box(css_classes=["end"], spacing=6)
        self.rec_glyph = Gtk.Label(label=GLYPH_RECORDING, css_classes=["glyph"])
        self.rec_time = Gtk.Label(css_classes=["num"])
        rec = Gtk.Box(css_classes=["recording"], spacing=5, valign=Gtk.Align.CENTER,
                      tooltip_text="Recording · click to stop")
        rec.append(self.rec_glyph)
        rec.append(self.rec_time)
        stop = Gtk.GestureClick()
        stop.connect("released", lambda *_: launch("mars-toggle-screen-record"))
        rec.add_controller(stop)
        self.recording = Gtk.Revealer(child=rec, transition_type=Gtk.RevealerTransitionType.SLIDE_LEFT,
                                      transition_duration=SLIDE_MS)
        end.append(self.recording)
        self.inbox = InboxIndicator(host, panel.inbox)
        end.append(self.inbox.reveal)
        self.vpn = Module("vpn", click=lambda: host.dispatch(["toggle", "vpn"]),
                          middle=lambda: launch("mars-vpn", "toggle"))
        self.network = Module("network", click=lambda: host.dispatch(["toggle", "wifi"]))
        self.sound = Module("sound", click=lambda: host.dispatch(["toggle", "sound"]),
                            right=panel.toggle_mute, scroll=panel.scroll_volume)
        self.bluetooth = Module("bluetooth", click=lambda: host.dispatch(["toggle", "bluetooth"]))
        self.cpu = Module("cpu", GLYPH_CPU, click=lambda: launch(os.environ.get("TERMINAL", "ghostty"), "-e", "btop",
                                                                  app=True))
        self.cpu.set_has_tooltip(True)
        self.cpu.connect("query-tooltip", panel.cpu_tooltip)
        self.battery = Module("battery", text=True, status=False, click=lambda: host.dispatch(["toggle", "power"]))
        for module in (self.vpn, self.network, self.sound, self.bluetooth, self.cpu, self.battery):
            end.append(module)
        root.set_end_widget(end)

    def icons(self) -> dict[str, Gtk.Widget]:
        """Each panel this bar opens -> the part that opens it."""
        return {"notifications": self.logo, "calendar": self.clock_module, "media": self.media,
                "claude": self.claude.module, "vpn": self.vpn, "wifi": self.network, "sound": self.sound,
                "bluetooth": self.bluetooth, "power": self.battery, "inbox": self.inbox.module}

    def icon(self, panel: str) -> Gtk.Widget | None:
        """The part of this bar that opens `panel`, if it's showing (its panel hangs under it)."""
        widget = self.icons().get(panel)
        reveal = {"media": self.media_reveal, "claude": self.claude.reveal, "inbox": self.inbox.reveal}.get(panel)
        if widget is None or not widget.get_mapped() or (reveal and not reveal.get_child_revealed()):
            return None
        return widget

    @property
    def connector(self) -> str | None:
        """Its monitor's name (eDP-1): asked each time, as a monitor just plugged in may
        not have one yet."""
        return self.monitor.get_connector()

    def destroy(self) -> None:
        self.win.destroy()


class BarPanel(Panel):
    name = "bar"
    css = CSS

    def __init__(self, host):
        super().__init__(host)
        self.bars: dict[Gdk.Monitor, Bar] = {}
        self.visible = True
        self.clock_timer = 0
        self.workspaces = []  # Hyprland's, as last read
        self.monitors = []
        self.media = None     # (label, playing, tooltip) or None
        self.locked = False   # the lock screen is up (nothing here shows: the title rests)
        self.bg = (None, None)

    # ── the panel protocol: the bar is always there, never "open" ──

    def build(self):
        display = Gdk.Display.get_default()
        self.network = Network(self.refresh_network)
        self.bluetooth = Bluetooth(self.refresh_bluetooth)
        self.vpn = Vpn(self.refresh_vpn)
        self.battery = Battery(self.refresh_battery)
        self.rec = Recording(self.refresh_recording)
        self.claude = ClaudeFeed(self)
        self.inbox = InboxFeed(self)
        self.players = Players(coalesced(self.on_players), keep_clock=True)
        try:
            from mars_shell.panels.media.lock import LockCanvas
            self.lock = LockCanvas(self.players)  # the lock screen's Now Bar
            self.lock.on_lock = self.on_lock
        except Exception as e:  # (it needs our hyprlock build; the bar doesn't)
            log(f"lock screen canvas: {e!r}")
            self.lock = None
        self.audio = Audio.shared()
        self.audio.watch(self.refresh_sound)
        self.events = hypr.Events(self.on_hypr)
        self.refresh_workspaces = coalesced(self.read_workspaces)
        self.swiping = None  # the bar whose pill a swipe is moving
        self.swipes = Swipes(self.on_swipe, self.on_swipe_end)
        Gio.bus_get_sync(Gio.BusType.SYSTEM).signal_subscribe(
            "org.freedesktop.login1", "org.freedesktop.login1.Manager", "PrepareForSleep",
            "/org/freedesktop/login1", None, Gio.DBusSignalFlags.NONE, self.on_sleep)
        monitors = display.get_monitors()
        monitors.connect("items-changed", lambda *_: self.sync_monitors())
        self.sync_monitors()
        self.tick_clock()

    def ensure_built(self) -> None:
        """(Panel's would add a key handler to self.win: the bar takes no keys, and there
        may be no monitor, so no window, yet.)"""
        if not self.built:
            self.build()
            self.built = True

    def on_preload(self):
        self.audio.when_ready(self.refresh_sound)
        self.on_players()
        self.show_bars(True)

    def show(self, args=()):
        self.ensure_built()
        self.show_bars(True)

    def hide(self, then=None):
        self.show_bars(False)
        if then:
            then()

    def toggle(self, args=()):
        self.show_bars(not self.visible)

    def on_command(self, args):
        """send bar toggle|show|hide (SUPER+SHIFT+SPACE); send bar recording (the screen
        recorder started or stopped)."""
        if args[:1] == ["recording"]:
            if self.built:
                self.rec.changed()
        elif args[:1] in (["toggle"], ["show"], ["hide"]):
            self.ensure_built()
            self.show_bars({"toggle": not self.visible, "show": True, "hide": False}[args[0]])

    def show_bars(self, visible: bool) -> None:
        self.visible = visible
        for bar in self.bars.values():
            bar.win.set_visible(visible)
        self.inbox.bars_shown()

    # ── monitors ──

    def sync_monitors(self) -> None:
        model = Gdk.Display.get_default().get_monitors()
        now = [model.get_item(i) for i in range(model.get_n_items())]
        for monitor in list(self.bars):
            if monitor not in now:
                self.bars.pop(monitor).destroy()
        for monitor in now:
            if monitor not in self.bars:
                bar = self.bars[monitor] = Bar(self, monitor)
                self.fill(bar)
                bar.win.set_visible(self.visible)
        self.win = next(iter(self.bars.values())).win if self.bars else None
        self.refresh_workspaces()

    def fill(self, bar: Bar) -> None:
        """Everything a new bar shows, from what's already known."""
        self.show_clock(bar)
        for refresh in (self.refresh_network, self.refresh_bluetooth, self.refresh_vpn, self.refresh_battery,
                        self.refresh_recording, self.refresh_sound):
            refresh(only=bar)
        self.show_media(bar)
        self.claude.refresh(only=bar)
        self.inbox.refresh(only=bar)

    def each(self, only):
        return [only] if only else list(self.bars.values())

    # ── clock ──

    def tick_clock(self) -> bool:
        for bar in self.bars.values():
            self.show_clock(bar)
        if self.clock_timer:
            GLib.source_remove(self.clock_timer)
        self.clock_timer = GLib.timeout_add(int((60 - time.time() % 60) * 1000) + 30, self.on_clock_timer)
        return GLib.SOURCE_REMOVE

    def on_clock_timer(self) -> bool:
        self.clock_timer = 0
        self.tick_clock()
        return GLib.SOURCE_REMOVE

    def show_clock(self, bar: Bar) -> None:
        now = time.localtime()
        bar.clock.set_label(time.strftime(CLOCK_TIME, now))
        bar.date.set_label(time.strftime(CLOCK_DATE, now))

    def on_sleep(self, _conn, _sender, _path, _iface, _signal, params) -> None:
        if not params.unpack()[0]:  # woke up: the timers slept too (they run on the monotonic clock)
            self.tick_clock()
            self.battery.changed()
            self.rec.changed()

    # ── workspaces ──

    def on_hypr(self, name: str, _data: str) -> None:
        if name in HYPR_EVENTS:
            self.refresh_workspaces()

    def read_workspaces(self) -> None:
        workspaces, monitors = hypr.query("workspaces"), hypr.query("monitors")
        if workspaces is None or monitors is None:
            return
        self.workspaces, self.monitors = workspaces, monitors
        workspaces = [w for w in workspaces if "id" in w]  # a special workspace can come without one
        for bar in self.bars.values():
            mon = next((m for m in monitors if m["name"] == bar.connector), None)
            if mon is None:
                continue
            active = mon["activeWorkspace"]["id"]
            here = {w["id"]: w for w in workspaces if w["monitor"] == bar.connector and w["id"] > 0}
            elsewhere = {w["id"] for w in workspaces if w["monitor"] != bar.connector}
            ids = set(here) | (set(PERSISTENT) - elsewhere) | ({active} if active > 0 else set())
            bar.workspaces.set([(i, LABELS.get(i, LABEL_OTHER), here.get(i, {}).get("windows", 0) == 0)
                                for i in sorted(ids)], active if active > 0 else None)

    def on_swipe(self, progress: float, toward: int) -> None:
        """A three-finger swipe moved (swipe.py follows it as Hyprland does): the
        focused monitor's pill follows it, `progress` of the way to `toward`."""
        if self.swiping is None:
            monitors = hypr.query("monitors") or []
            focused = next((m for m in monitors if m.get("focused")), None)
            self.swiping = next((b for b in self.bars.values() if focused and b.connector == focused["name"]), None)
        if self.swiping:
            self.swiping.workspaces.follow(toward, progress)

    def on_swipe_end(self, target) -> None:
        """The fingers lifted. Hyprland goes to `target` (None: stays): the pill goes on
        from where the fingers left it at once, and Hyprland's own report, read a moment
        later, corrects it if the two ever disagree."""
        bar, self.swiping = self.swiping, None
        if bar:
            bar.workspaces.release(target)
            GLib.timeout_add(SWIPE_CHECK_MS, lambda: self.refresh_workspaces() and False)

    def pick_workspace(self, ws_id: int) -> None:
        hypr.dispatch(f"hl.dsp.focus({{ workspace = '{ws_id}' }})")

    def bg_color(self) -> Gdk.RGBA:
        """@bg (the active workspace's label, on the pill), as of the current theme."""
        mtime = self.host.theme.mtime
        if self.bg[0] != mtime:
            self.bg = (mtime, self.host.theme.color("bg"))
        return self.bg[1]

    # ── media ──

    def on_players(self) -> None:
        if self.lock:
            self.lock.update()
        player = self.players.current()
        status = player.props.playback_status if player else None
        info = self.players.track(player) if player else None
        if not info or not info["title"] or status not in (PLAYING, PAUSED):
            self.media = None
        else:
            second = " · ".join(x for x in (info["artist"], info["album"]) if x)
            tooltip = "\n".join(x for x in (info["title"], second, identity(player)) if x)
            self.media = (bar_label(info), status == PLAYING, tooltip)
        for bar in self.bars.values():
            self.show_media(bar)

    def on_lock(self, locked: bool) -> None:
        self.locked = locked
        for bar in self.bars.values():
            self.show_media(bar)

    def show_media(self, bar: Bar) -> None:
        if self.media is None:
            bar.media_reveal.set_reveal_child(False)
            bar.title.set_running(False)
            return
        label, playing, tooltip = self.media
        bar.title.set_text(label)
        bar.title.set_running(playing and not self.locked)
        bar.media.set_tooltip_text(tooltip)
        (bar.media.remove_css_class if playing else bar.media.add_css_class)("paused")
        bar.media_reveal.set_reveal_child(True)

    def on_media_click(self, gesture, _n, _x, _y) -> None:
        button = gesture.get_current_button()
        if button == 1:
            self.host.dispatch(["toggle", "media"])
        elif button == 2:
            self.media_control("play-pause")

    def media_control(self, cmd: str) -> None:
        threading.Thread(target=control, args=(cmd,), daemon=True).start()  # (playerctl: ~10 ms)

    def panel_at(self, win: Gtk.Window, x: float, y: float) -> str | None:
        """The panel whose bar icon is at (x, y) of a full-screen layer `win` (its coordinates
        are its monitor's, and the bar is along that monitor's top), if any: a popover's
        layer covers the bar, and hands it a click on another icon (window.click_off)."""
        surface = win.get_surface() if self.visible and 0 <= y < HEIGHT else None
        monitor = Gdk.Display.get_default().get_monitor_at_surface(surface) if surface else None
        bar = self.bars.get(monitor)
        if bar is None:
            return None
        for name in bar.icons():
            widget = bar.icon(name)
            ok, rect = widget.compute_bounds(bar.win) if widget else (False, None)
            if ok and rect.get_x() <= x < rect.get_x() + rect.get_width():
                return name
        return None

    def icon_span(self, panel: str) -> tuple[float, float, float, float] | None:
        """Where the icon that opens `panel` is on the focused monitor's bar, for popover() to
        hang the panel under: (left, width, the monitor's width, the x to grow out of), in
        logical px from the monitor's left edge. The x is where the pointer is if it's on
        that icon (a click on the long song title), else the icon's middle. None when no
        bar shows that icon (bar hidden, icon not shown)."""
        focused = next((m for m in self.monitors if m.get("focused")), None)
        bar = next((b for b in self.bars.values() if focused and b.connector == focused["name"]), None) \
            or next(iter(self.bars.values()), None)
        widget = bar.icon(panel) if bar else None
        if widget is None:
            return None
        ok, rect = widget.compute_bounds(bar.win)
        if not ok:
            return None
        left, width = rect.get_x(), rect.get_width()
        aim = left + width / 2
        cursor = hypr.query("cursorpos") if focused else None
        if cursor:
            x, y = cursor["x"] - focused["x"], cursor["y"] - focused["y"]
            if left <= x <= left + width and 0 <= y <= HEIGHT:
                aim = x
        return left, width, bar.win.get_width(), aim

    # ── the status icons ──

    def refresh_network(self, only=None) -> None:
        n = self.network
        if n.hotspot:
            glyph, tip = GLYPH_HOTSPOT, "Personal Hotspot is on"
        elif n.kind == "connected":
            glyph, tip = GLYPH_WIFI[n.bars], n.name or "Wi-Fi"
        elif n.kind == "connecting":
            glyph, tip = GLYPH_WIFI_WAIT, "Joining…"
        elif n.kind == "disconnected":
            # on but joined to nothing: the empty fan, not the struck-through one (that's off)
            glyph, tip = GLYPH_WIFI[0], "Not connected"
        else:
            glyph, tip = GLYPH_WIFI_OFF, "Wi-Fi is off"
        for bar in self.each(only):
            bar.network.set(glyph, tip)

    def refresh_bluetooth(self, only=None) -> None:
        b = self.bluetooth
        glyph = {"off": GLYPH_BT_OFF, "on": GLYPH_BT, "connected": GLYPH_BT_ON}[b.kind]
        tip = {"off": "Bluetooth is off", "on": "Bluetooth"}.get(b.kind) or "\n".join(b.devices)
        for bar in self.each(only):
            bar.bluetooth.set(glyph, tip)

    def refresh_vpn(self, only=None) -> None:
        s = self.vpn.state
        for bar in self.each(only):
            bar.vpn.set(s.get("text", ""), s.get("tooltip", ""), (s.get("class") or "off",))
            bar.vpn.set_visible(bool(s))

    def refresh_battery(self, only=None) -> None:
        b = self.battery
        for bar in self.each(only):
            bar.battery.set(b.text, b.tooltip, b.classes, text=f"{b.capacity}%" if b.capacity is not None else "")
            bar.battery.set_visible(b.capacity is not None)

    def refresh_recording(self, only=None) -> None:
        on, s = self.rec.since is not None, self.rec.seconds
        for bar in self.each(only):
            bar.recording.set_reveal_child(on)
            if on:
                bar.rec_time.set_label(f"{s // 60}:{s % 60:02d}")
                (bar.rec_glyph.add_css_class if s % 2 else bar.rec_glyph.remove_css_class)("beat")

    def refresh_sound(self, only=None) -> None:
        if not self.audio.ready:
            return
        vol, muted = self.audio.level("sink")
        pct = round(vol * 100)
        glyph = GLYPH_MUTED if muted else GLYPHS_VOLUME[min(2, int(vol * 3 - 1e-9)) if vol > 0 else 0]
        tip = "Muted" if muted else f"Volume: {pct}%"
        for bar in self.each(only):
            bar.sound.set(glyph, tip)

    def toggle_mute(self) -> None:
        self.audio.when_ready(lambda: self.audio.set_muted("sink", None))

    def scroll_volume(self, direction: int) -> None:
        osd = self.host.panel("osd")
        if osd:
            osd.on_command(["volume", "down" if direction > 0 else "up"])

    def cpu_tooltip(self, _widget, _x, _y, _kb, tooltip) -> bool:
        load = os.getloadavg()[0]
        temp = cpu_temp()
        tooltip.set_text(f"Load {load:.2f}" + (f" · {temp:.0f} °C" if temp else "") + "\nClick for btop")
        return True
