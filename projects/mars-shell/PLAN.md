# mars-shell: one resident GTK host for the panels

Status (2026-11-10): phases 1-4 done. In the host: the bar (waybar
gone; it only stands in if the host can't run), the launcher (anyrun gone), session, power, clipboard, emoji, osd,
media (and the lock screen's Now Bar), wifi, Bluetooth (blueberry gone), sound
(pavucontrol only behind Sound Settings…; the OSD's volume keys use the same in-process
WirePlumber client), vpn, notifications (swaync gone), the polkit agent (polkit-kde no
longer started). The host is a systemd user service with a watchdog. The kit became
shared/ (README.md has the layout and the design rules); panels are packages under
mars_shell/panels/ and the bin/ scripts are shims. Results and lessons are at the end;
the original plan below is kept as written.

## Why

Every panel starts Python and GTK from scratch on each click: 400-800 ms before it
shows (measured: mars-session ~400, mars-power ~630, the mars-media panel ~730-800).
Warm, the same window opens in 50-110 ms (mars-clipboard as a daemon: ~70 ms).

Keeping one daemon per panel would fix speed, but every GTK process pays its own
~35-40 MB of private memory (renderer, GL context, heap; the libraries are shared).
Today four already do: mars-osd (PSS 37 MB), mars-clipboard (42), mars-emoji (137),
mars-overview (20). One host pays that base once.

## Shape

- **mars-shell**: one `Gtk.Application`, resident from login, never exits. Its ~40 MB
  base is what makes every open instant.
- **Panels are loaded into it**, built on first open, shown and hidden after that,
  and **unloaded** (widgets destroyed, caches dropped, `gc.collect()` +
  `malloc_trim(0)`) after sitting unused. An open after an unload rebuilds just the
  panel (~50-150 ms), never the 0.5 s cold start.
- **The scripts stay the single source.** The host imports each script file as a
  module (`importlib`, so `__main__` blocks don't run; the layer-shell LD_PRELOAD is
  already set, so their re-exec check is a no-op). Each script's
  `Panel(Gtk.Application)` becomes a plain class implementing the panel protocol.
  Its non-GTK modes (`mars-power waybar`, `mars-media waybar`, the vpn daemon, the
  lock-screen Now Bar feed) stay separate processes, as now: they don't load GTK
  and are small (10-26 MB).

### Panel protocol (projects/mars-shell/mars_shell/panel.py)

```python
class Panel:
    name = "power"              # namespace mars-power, CSS scope, IPC name
    css = CSS                   # scoped by the host, see below
    unload_after = 10 * 60      # s hidden before unloading; None = never (osd)
    def build(self, app): ...   # create its windows, hidden
    def show(self, args): ...   # read fresh data, start refresh timers, present
    def hide(self): ...         # stop timers, drop per-open data (rows, textures)
    def unload(self): ...       # destroy windows, drop caches
```

The host owns: toggle/show/hide routing, the leave animation, unload timers, CSS
providers, IPC, the pidfile, and debug timings (`MARS_SHELL_DEBUG=1`: signal to first
frame, per open).

### IPC: a datagram socket and a C client

- The host listens on `$XDG_RUNTIME_DIR/mars-shell.sock` (unix datagram). A message is
  words: `toggle power`, `open media`, `osd volume up`.
- **`mars-shell-send`**, ~40 lines of C (projects/mars-shell/send.c, built by
  setup.sh, output gitignored): sends one datagram, ~1 ms. If nothing is listening it
  exits non-zero, and the caller starts the host with that message (`mars-shell
  --then "toggle power"`): the click still works, just cold.
- Waybar's on-clicks and the Hyprland binds call the fast path (`mars-shell toggle
  power`, a bash wrapper over the C client). The old commands (`mars-power`,
  `mars-session`, `mars-clipboard`, `mars-emoji`, `mars-media`) keep working: with no
  arguments they forward to the host.
- Volume and brightness keys go through the C client too. Today each press (25/s
  while held) spawns a Python client (~25-30 ms CPU each); C makes holding a key nearly
  free. If the host is down, `mars-osd` still does the action itself, without the
  pop-up, as now.

### The kit: components and motion, shared

Today each panel re-implements the same pieces: two `Spring` classes (mars-osd,
mars-media) plus mars-emoji's own scaler and curves; the fallback colors in four files;
layer-shell window setup in seven; `@keyframes` in four; capsule drawing in two. One
copy of each, in `mars_shell/kit/`, gives every panel the same look and the same feel:

- **motion.py**: `Spring` (one implementation, sub-stepped) and named presets:
  `GLIDE` (no overshoot: bars, numbers), `SNAP` (fast, ~15% overshoot: toggles),
  `POP` and `WOBBLE` (icon reactions), `STRETCH` (rubber band). The panel entrances and
  exits (grow out of the bar icon, shrink back into it; spring up from the centre) as
  CSS snippets, so every panel moves the same way. Rules: entrances ease out, exits
  ease in and run quicker, nothing over ~300 ms, and every motion can be interrupted.
- **theme.py**: colors (colors.css, with the one fallback), reloaded on theme change;
  tokens for radii, glass (fill alpha, blur, border, shadow), spacing and fonts.
- **window.py**: the layer-shell window factory (namespace, anchors, keyboard mode,
  margins under the bar) and the transparent click-outside-to-close catcher.
- **widgets**: `GlassCard`; `Pill` (the OSD's); `LevelBar` (glide, stretch past the
  ends, drag and scroll); `IconToggle` (slash or padlock with the press/pop reaction);
  `TileButton` (the session menu's); `KeyList` (arrow, Tab and PgUp/PgDn navigation over
  rows, eased scroll: clipboard, session, emoji's lists); drawing helpers (capsule,
  slashed icon, theme icon).

Panels move onto the kit as they move into the host, so phase 1 builds the kit too.
Fewer copies of the same code also means a little less memory per panel, but the main
saving is the shared process.

### CSS scoping

Every panel styles `.main`, `window`, `*` and the rest globally, so in one process they
would collide. The host scopes each panel's CSS on load (`scope_css(css, "power")`):
`window` becomes `window.mars-power`, other selectors get `window.mars-power`
prepended, and `@keyframes` names get a `power-` prefix. One shared provider holds
`colors.css` (mars-theme), reloaded when the theme changes.

### One main loop: rules

A panel blocking the loop stalls every other panel, the OSD's springs included. So:
anything that can take over ~10 ms (cliphist, playerctl, wpctl, downloads) runs off
the main thread and comes back via `GLib.idle_add`, as the clipboard thumbnails do
now. Refresh timers run only while their panel is shown.

### Failure

A Python exception in one panel's callback is printed and the host carries on. A hard
crash takes every panel down; the next key or click restarts the host (the C client
sees nothing listening), so the cost is one cold open.

### Judy's laptop (setup.sh path)

- New files are in the stowed `mars` package and `projects/mars-shell`; setup.sh builds
  `mars-shell-send` (make, like mars-caret) and gitignores it.
- autostart.lua: `uwsm-app -- mars-shell --daemon` replaces the osd, clipboard and
  emoji daemons, one phase at a time.
- setup.sh stops the daemons each phase retires (it starts new ones already; nothing
  stops removed ones today).

## Phases

Each phase: measure before and after (open latency: launch to first frame; memory:
PSS of every GTK process), then commit on its own.

0. **Baseline.** Record the numbers above for every panel and daemon.
1. **Host core + mars-session, mars-power, mars-clipboard.** IPC, C client, CSS scoping,
   lifecycle and unload. Check that an unload really returns memory (RSS/PSS before and
   after; GSK glyph and texture caches are per window, so destroying windows should
   free them).
2. **mars-osd + the mars-media panel.** The OSD never unloads (`unload_after =
   None`) and moves its worker to the host. Media is the biggest (3120 lines, 6
   threads); its waybar feed and lock-screen canvas stay where they are.
3. **mars-emoji + mars-vpn.** Emoji keeps its caret placement and its own open
   animation and unloads after 15 min (its textures are most of its 137 MB). vpn
   waits until the session working on it has committed.

4. **Handrolled services** (measured 2026-11-10, RSS / PSS), most worth it first:
   - **polkit agent**: polkit-kde-authentication-agent-1 is 248 MB RSS (Qt + KDE
     frameworks, nothing else here uses them). A mars-shell prompt through the
     `PolkitAgent` typelib (installed): the same glass card, password and fingerprint
     (the fingerprint prompts come from PAM through polkit's helper; the agent only
     shows them). Security-sensitive, so it's done carefully and tested on pkexec,
     Bitwarden unlock and mars-power's limit.
   - **notifications**: swaync (94 MB RSS / 35 PSS, GTK3). A
     `org.freedesktop.Notifications` server in the host: toasts in the OSD's pill style
     on the same springs, a history panel with Do Not Disturb, actions, replace-ids and
     urgency. The largest UX gain of the list.
   - **volume through WirePlumber**: the OSD runs `wpctl` for every key repeat; the `Wp`
     typelib (installed) sets and reads volume in-process, and can follow changes made
     elsewhere.
   - **audio / Bluetooth / Wi-Fi panels**: today the bar opens pavucontrol, blueberry
     and iwgtk windows. Quick panels in the host (WirePlumber; BlueZ and iwd over D-Bus),
     output and input device, per-app volume, pair and connect.
     **Wi-Fi: done** (2026-11-10, `mars-wifi`, replaced iwgtk): iwd over D-Bus through an
     object manager (signals, no polling), the panel is iwd's agent for joins it starts
     (password asked in the row), details, saved networks, hidden/WPS, captive-portal
     check. Rows/groups moved into `kit/rows.py` for mars-vpn to share. Next: hotspot.
     **Bluetooth and sound: done** (2026-11-10): BlueZ through an object manager, the
     panel BlueZ's agent only while it pairs; sound through `shared/audio.py`, a
     WirePlumber (`Wp`) client the OSD shares (key to frame 2-4 ms, was 18-35).
   - **launcher**: anyrun (69 / 21 MB) already waits as a daemon and is fast; moving it
     in would mostly unify its look. Low priority.
   - **the bar** (last, biggest): waybar (60 / 27 MB) plus the processes feeding it
     (`mars-power daemon` and `waybar`, `mars-media waybar`, the vpn daemon, a
     `gdbus monitor`, a `tail`: ~110 MB RSS). A bar in the host reads the same data
     in-process.

   Keep as they are: pipewire and wireplumber, the portals, hypridle, hyprsunset, swaybg,
   gvfs (file managers need it). easyeffects is the largest at 134 MB PSS, but it's
   real-time audio DSP, not UI: keep it if you use its effects, drop its autostart
   if not.

## Quick wins, no host needed

- **Leaked `udevadm monitor` processes.** `mars-power daemon` and `waybar` each spawn
  one (`udev_monitor()`), and it outlives them when they restart: 12 running on
  2026-11-10, 9 of them orphans, ~6.5 MB each. Read the events with the `GUdev`
  typelib (installed) instead: no child process at all.
- **blueberry-tray** (61 / 27 MB): started by /etc/xdg/autostart; the bar already has a
  Bluetooth module. A stowed `~/.config/autostart/blueberry-tray.desktop` with
  `Hidden=true` turns it off on both laptops.
- **localsearch-3** (GNOME's file indexer, 27 MB, 0.4% CPU at idle): D-Bus activated
  even though its autostart is GNOME-only. Masking it costs only Nautilus' full-text
  search.

Not moving: mars-overview (its own memory model; the live-others trial) and mars-lens
(rare, heavy screen capture).

## Expected

- Opens: 50-110 ms for every panel, instead of 400-800 ms.
- Memory at rest (everything unloaded except the OSD): the host's base, about 40-50 MB
  PSS, instead of ~216 MB for today's osd + clipboard + emoji daemons. These are
  estimates until phase 1 measures them.
- CPU at rest: 0%. Held volume/brightness keys: less than now (C client).
- With phase 4: polkit-kde (248 MB RSS), swaync (94), blueberry-tray (61) and, last,
  waybar with its feeders (~170) gone; each replaced by a panel that costs a few MB
  inside the host while loaded and nothing once unloaded.

## Phase 1: results and lessons (2026-11-10)

Launch to mapped (bench.sh), including the launcher:

| panel     | before                  | after                         |
|-----------|-------------------------|-------------------------------|
| session   | 432-450 ms              | 50 ms (first open, built: 147) |
| power     | 615-618 ms              | 42-54 ms (first: 94)          |
| clipboard | 517 cold / 70 as daemon | 70-87 ms (first: 138)         |

Message to first frame (MARS_SHELL_DEBUG=1): session 8-15 ms, power 23-32, clipboard
39-58 (it reads the history and builds rows on every open).

Memory: the host is ~56-60 MB PSS with the three panels; it replaced the clipboard
daemon (42 MB). The saving comes with phases 2-3 (osd 36 MB, emoji 143 MB).

What changed from the plan, and why:

- **Panels stay built; no unload by default.** Measured, unloading a panel freed ~1 MB:
  the ~30 MB the first window costs is GTK's renderer, driver and caches warming up
  (that is what makes opens fast), not the panels. And destroying a panel leaked it:
  signal handlers that capture widgets or self make cycles through GTK that Python's gc
  can't see. So panels stay built, drop heavy data in on_hide(), and the host
  malloc_trims after a close. A panel may still opt in to unloading; the debug log then
  checks half a second later that it really went.
- **Renderer: Vulkan (GTK's default) is the light one.** Same three panels: Vulkan
  45 MB, GL (ngl) 154 MB, cairo 64 MB and slower.
- **Animations need a time limit.** With the screen locked or the output off, the
  compositor stops sending frames, so a Presence leave never finished and the panel never
  closed. leave() now ends by 450 ms regardless.
- **Slow reads go off the main loop.** mars-power's battery read was 110 ms (each sysfs
  attribute is a trip to the embedded controller, ~110 ms when it wakes); it now reads
  `uevent` once (5 ms warm, which also cuts the bar's and daemon's EC wakeups) on a
  worker thread.
- **Quick wins done:** the `udevadm monitor` leak is gone (mars-power reads uevents from
  a netlink socket itself); blueberry's tray is off (setup.sh). localsearch stays: it was
  already limited to the personal folders on purpose (setup.sh), for Nautilus search.

Still to do in phase 1's spirit: the kit widgets (TileButton, KeyList, LevelBar,
IconToggle) arrive as phase 2 needs them; mars-vpn's panel joins once its session is done.

## Phases 2-4: what changed from the plan (2026-11-10)

- **Panels stay built, and are packages, not imported scripts.** Splitting each script
  by concern (system/daemon/bar feed/panel) made the GTK-free parts runnable on their
  own (`mars-shell cli NAME`), so systemd units and waybar call the same code without
  GTK. kit/ became shared/, with tokens.py the one place the design's numbers live.
- **Presence animates a picture of the card**, rendered once per animation. Scaling the
  live widget made GSK keep glyphs at every intermediate scale: the host grew ~4-5 MB
  every ten opens; with the picture it's flat. The OSD opts out (its bar moves while
  it enters).
- **PRELOAD** builds the OSD, emoji, notifications and polkit at startup: their first
  show must be instant, and notifications/polkit must own their bus names from login.
- **The polkit agent implements polkit's D-Bus agent interface itself**: returning an
  error from PolkitAgent.Listener's async vfunc crashes PyGObject. Testing an agent by
  cancelling or failing PAM conversations counts toward pam_faillock (3 lock the
  account for 10 minutes); don't.
- **Notifications** honour replace-ids and the x-canonical-private-synchronous hint (the
  vpn daemon's reconnect status), and a user D-Bus service file makes D-Bus start
  mars-shell, not swaync, for an early notification.

## The bar (2026-11-10)

waybar and what fed it are gone: waybar itself, `mars-power waybar`, `mars-media waybar`
(which also drew the lock screen's Now Bar: that moved into the host with it), a
`tail -F` of the VPN daemon's file and the recording pill's shell loop. The VPN and power
daemons stay their own processes (the VPN's kill switch mustn't depend on the UI).

- Memory, measured fresh (host started, 25 s, PSS): the host with the bar 142 MB, without
  it 132 MB, so the bar costs ~10 MB in the host. What it replaced was ~38 MB
  (PSS + swapped: waybar 13, the media feed 17, the power feed 7, tail and the
  recording loop ~1): ~28 MB less.
- Nothing polls. Hyprland's event socket for workspaces; iwd's signal-level agent (iwd
  says when the signal crosses a band; waybar read it every 3 s); BlueZ, WirePlumber
  and MPRIS signals; the VPN daemon's file (inotify); kernel power uevents, with a
  battery read every 15 s for the slow creep of the percentage (waybar's feed: 5 s).
- The song title scrolls when it's too long (shared/marquee.py). At 60 frames a second
  with a masked fade it cost the host ~7% of a core and Hyprland ~5% while scrolling;
  it now steps whole device pixels on a timer (~45 a second at a 1.6 scale) with
  gradient fades: ~1.25% of a core in the host while it scrolls, ~0.25% at rest, and
  under 1% more in Hyprland (measured over 20 s each). It rests while the screen is
  locked.
- Failsafe: mars-shell.service restarts the host on a crash (tested: SIGSEGV, back in
  ~2 s) and on a hung main loop (WatchdogSec=15; tested with SIGSTOP: replaced after
  15 s). RestartMode=direct keeps a single restart from passing through "failed", which
  would start the fallback. After four failures in a minute it gives up and
  mars-bar-fallback.service runs waybar (tested); starting mars-shell stops it again.
- KillMode=process: a restart takes only the host, not what its panels started.
- The pill follows a three-finger workspace swipe while the fingers move (Hyprland only
  reports the switch once they lift): swipe.py reads the touchpad through its own
  libinput (ctypes) with Hyprland's pointer speed, so its distance is Hyprland's,
  acceleration included. A raw sum of the deltas drifted (back and forth past the cap,
  a quick flick), so it replays Hyprland 0.57's own rules update by update (the 5-unit
  start, the one-workspace cap, the direction lock, the ends, the commit by distance or
  speed) and knows on release where Hyprland goes; the workspaces are read again
  200 ms later in case the two ever disagree. ~0.4% of a core while the touchpad is in use, nothing at rest. Needs the
  `input` group (as mars-overview's swipes do).

## The launcher (2026-11-10)

anyrun (its daemon, ~21 MB PSS idle, and a provider process per open) and its seven
plugins are replaced by `panels/launcher`: the same card, place and keys, in the host.

- What anyrun's plugins did, by the same prefixes: apps with their actions, a calculator
  (arithmetic in-process; units and currencies through qalc, `libqalculate`, where rink
  was), symbols by Unicode name, `?` web search, `:sh`, `:def` (dictionaryapi.dev, which
  answers ~1 request in 3 with a 502: retried), `:xx` translation.
- New: apps ranked by frecency (shared/frecency.py), the most used suggested with
  nothing typed; open windows by title (Enter goes to the window); colors; the web
  search offered when nothing matches; Shift+Enter for a row's other action.
- A keystroke's search takes ~3 ms over ~100 apps, the windows and the symbols; the app
  list is read at startup (20 ms) and again only when an app is installed or removed.
- The card grows and shrinks with its results on a spring (motion.Grow). Its layer
  covers the screen (transparent but for the card) because GTK won't shrink a layer
  window, and a layer resized every frame would cost more anyway; a click outside the
  card closes it.
- The host measured 150 MB PSS with the launcher built, against 142 MB earlier with
  only the bar (not a clean A/B: other changes landed in between).
- Timers and reminders (2026-11-11): "tea 10m", "call judy at 5", "tomorrow 9am
  dentist". The row says what it read (the day, the time, how long until) before Enter.
  Each is a transient systemd user timer (OnCalendar, so a laptop asleep at the time
  rings on waking); `~/.local/state/mars/timers.json` lists the unrung ones, so the host
  sets them again after a reboot. Nothing of ours runs while one waits; ringing is a
  critical notification (through Do Not Disturb) with Snooze, and the freedesktop alarm
  sound. Ambiguous times follow fixed rules, said back in the row: "at 5" is 17:00, "at
  9" whichever 9 comes next, an alarm's "7" is the morning, a bare 12 is noon.
- Key bindings by what they do (2026-11-11): "close window", "screenshot", "how do i
  float a window". A row is a binding's description with its keys; Enter runs it, 150 ms
  after the launcher closes, so it acts on the window you were in. `hyprctl binds` gives
  the keys and descriptions but no way to run one, so hypr/shortcuts.lua (sourced before
  the bindings) wraps hl.bind to keep each action under its keys, and the launcher calls
  mars_run_binding(keys) over Hyprland's socket (`eval`). A binding needs a description
  to show; the ones without got one.
