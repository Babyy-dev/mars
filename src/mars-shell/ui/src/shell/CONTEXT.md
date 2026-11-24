# src/shell

Windows, layer surfaces, frame pacing and measuring: what QML can't do itself.

## Windows and memory

- `LayerSurface` (wlr-layer-shell through LayerShellQt) and `AppSurface` (an xdg toplevel:
  shared/window.py app_window, for the Inbox and Dictation) hold their items for their whole
  life. Their QQuickWindow (GL context, render thread, scene graph) exists only while `shown`,
  unless `keepWindow` (PanelSlot sets it on warm key-driven panels: an open ~20 ms sooner for
  ~4.7 MB). This is the memory design chosen over the other toolkits' ways.
- `Shell::scheduleTrim`: 500 ms after the last window closes, `malloc_trim(0)` gives back the
  heap a destroyed window left (112 to 29 MB private in the toolkit comparison). Deleting a
  QQuickWindow waits for its render thread, so nothing of it is in use by then; every close
  restarts the timer, so a burst trims once.
- A window is never destroyed from inside a frame (springs settle in afterAnimating): the
  threaded loop would still commit that frame after the layer surface is gone, a protocol
  error on the next show. Hiding is done on the next turn of the event loop, and so is the new
  window a changed `output` asks for: an `output` bound to a panel's state changes inside a
  frame (the overview's ends when its zoom arrives), and a window deleted there is used after
  free by the sync that follows afterAnimating (two mars-ui crashes, 2026-11-17).
- A layer surface can't move to another output: a new output means a new window.
- `Shell.outputs` are the outputs the shell dresses (bar, wallpaper, lock faces, veils);
  `Shell.bareOutputs` the ones it leaves bare. The live profile leaves headless outputs bare
  (`hyprctl output create headless NAME`, which other sessions' UI tests make and sometimes leave
  behind: five of them once cost ~270 MB of CPU and ~300 MB of GPU memory). A headless output is
  told by its wl_output make and model, which Hyprland 0.57 copies from Aquamarine's output and
  which its headless backend never sets (`QScreen::manufacturer()` and `model()` both empty);
  names are the tests' choice and mean nothing. A dev ui dresses every output, and one pinned with
  `--output` only that one, headless or not, so the test rigs keep working. A bare output still
  gets a black lock surface while locked: Hyprland sends `locked` only once every output has a
  lock frame (else after 5 s), and a headless output can be captured. The lists change only when
  a screen comes or goes, and then a trim follows, since each dressed output's windows and
  pictures go with it.
- `configure()` sets every layer-shell property each time: LayerShellQt's defaults (all
  anchors, keyboard on demand, activate on show) are wrong for a shell.
- `takeKeyboard()` is for a keyboard-on-demand surface that must have the keys now (a reply
  field opened in a toast): Hyprland gives an on-demand layer the keyboard only when the pointer
  next moves over it, so the surface asks for exclusive until its window is active, then on
  demand again. Hyprland keeps the focus there across that change while the pointer is over it
  (it simulates a pointer move), and the pointer moving to a window later takes it away.
- No surface takes the keyboard in the dev profile, whatever it asks: a focus grab on a machine
  someone is typing on sends their keys into our window.
- Input regions copy window.clicks_only_on: each clickable item's rect grown by 1 px; an empty
  list means the whole surface takes clicks. Qt reads an empty mask as "everything", so a list
  with nothing visible sets a 1 px mask off-surface.
  The region is measured again after every drawn frame, so it follows cards that slide or
  reflow after the last setInputItems call; a click on a toast never falls through to the app.
- AppSurface: no client-side title bar (QT_WAYLAND_DISABLE_WINDOWDECORATION=1, set in main);
  Hyprland draws border, corners, shadow and blur. It has an alpha channel and a transparent
  clear colour, so Qt sets no opaque region and Hyprland blurs behind the whole window, as it
  does for a terminal drawing its own translucent ground; AppWindow paints the glass on top. It
  asks for no background-effect object: Hyprland's own window blur already follows its rounded
  corners, and an empty region would turn the blur off. With `blurAreasOnly` (AppWindow
  `cardOnly`) it asks for the object with its first buffer, and Hyprland then blurs only the
  BlurArea region (without the object, the whole box). Min and max size reach xdg_toplevel
  only before mapping: Hyprland clamps a floating window to new hints and re-centres it. A user's close only hides
  it (it reopens as it was, its last size kept). Its app id is the host's,
  `dev.marsian.shell` (dev: `dev.marsian.shell.next-dev`), so Hyprland's window rules for
  today's Inbox and Dictation apply. Mapping it moves Hyprland's monitor focus (Qt asks
  xdg-activation on show); tests give focus back.

## Blur (ext-background-effect-v1)

- GTK asks for blur from what a `.glass` draws; we ask from `BlurArea` items, collected every
  frame (afterAnimating) and sent with that frame's commit.
- A wl_region has no curves: a rounded rect goes as one-pixel rows at the corners, each as wide
  as the curve is at that row's middle. A Presence scaling it scales the corners too.
- An ancestor whose `blurGate` property is false hides the blur: Presence sets it while leaving
  and half faded, as the Python's stand-ins did.
- Without the object Hyprland blurs behind any window it can see through (what AppSurface relies
  on); a GTK 4.24 window without backdrop-filter sends an empty region to stop that.
  The manager global may arrive after a surface: a layer asks for its object on its first frame
  with a BlurArea. `BackgroundEffect` is the one place for this, used by both surfaces.

## Launch tokens (Launch, xdg-activation-v1)

- Every core call that starts or hands something to an app goes through `Launch.call` (same
  arguments as `Core.call`): `spawn.*`, `handlers.open`, `notify.invoke`, `launcher.activate`,
  `calendar.join`, `wifi.signin`, `link.reveal`. It asks Hyprland for an xdg-activation token
  with the last input serial and seat (the click or key that led here) and the surface that
  input went to, then sends the call with `token`. Core gives it to the app as
  `XDG_ACTIVATION_TOKEN`, so a running app taking the hand-off (Zen opening a link, VS Code)
  comes forward with focus instead of only turning urgent.
- Our own binding, not Qt's `requestXdgActivationToken`: that one works per window kind
  (LayerShellQt's and Qt's xdg-shell each have their own), and when the global is missing it
  answers nothing. Ours is one path for every surface and sends `set_app_id` never: no ui path
  knows the desktop id before core resolves it, and Hyprland 0.57.2 stores it unread.
- Hyprland answers `done` inside the commit, so a token costs one roundtrip; after 100 ms the
  call goes without one. Without the global it goes at once. A token from an old serial is
  "urgent-only" in Hyprland, never refused.

## Frame pacing (FramePacer, P3b2)

- Qt's threaded loop asks for its next frame right after the previous sync, while the render
  thread still draws. QtWayland (Mesa supports a non-blocking swap, so QtWayland emulates swap
  interval 1 in QWaylandGLContext::swapBuffers: waitForFrameSync, then eglSwapBuffers) lets the
  request through at the frame callback of the frame before, so while anything animates each
  frame is synced a refresh early and waits a refresh in the swap: typed input shows a refresh
  late.
- The pacer holds an UpdateRequest that arrives between a frame's sync (afterSynchronizing, not
  beforeFrameBegin: render-thread-only frames such as a marquee's must not hold the GUI's
  requests) and its afterFrameEnd, and asks again after the commit; QtWayland then holds it
  until that frame's callback. A held request whose frame never ends (synced with no swapchain)
  is asked again after 100 ms.
- Cost: a paced frame must be made within one refresh instead of nearly two.
- Only `lowLatency` windows (the launcher) hold requests; every threaded window reports its
  syncs. While another window synced in the last 50 ms (three refreshes at 60 Hz) a paced
  window steps back to Qt's pacing: the GUI thread then blocks in that window's sync up to a
  refresh, and a paced frame has none to spare (604 missed refreshes in 37 s against 8).
- Under the basic render loop it does nothing: that loop already syncs at the frame callback.

## Measurement switches (read once, in MeasurementSwitches)

- `MARS_UI_PACING`: `fresh` (default), `qt` (Qt's own), `all` (every window paced), `late`
  (paced, and while frames follow each other the sync waits until `MARS_UI_PACE_MARGIN_MS`,
  default 4, before the next refresh; rejected in P3b2, kept for tests).
  `MARS_UI_PACE_SOLO=0`: no step-back.
- `MARS_UI_TIMING=1` (or `MARS_UI_TRACE=1`): `FrameTiming` reports, as `mars-ui: timing NAME
  WHAT SECONDS [TAGS]` on CLOCK_MONOTONIC (Shell.now() and Hyprland's presentation clock):
  `swap1` (first frame of a show handed over), `present1` (each of the first 4 frames of a show
  on screen, tagged frameN: the compositor drops a first frame a second replaced before the
  refresh, so the earliest counts), `present` (a later frame carrying `Shell.mark` tags),
  `discard`. A first-open time is present1 minus the command's send; typing latency is a key's
  time to the `present` carrying its mark. Feedback is asked before the frame's swap, so it
  rides on the commit carrying that frame.
- `MARS_UI_TIMING=2` adds every frame: `frame ID A ANIM BEGIN SYNC RENDERED SWAPPED` (A: a
  spring moved; SWAPPED - RENDERED is the swap's wait for a frame callback) and each frame's
  `present`.
- `MARS_UI_SWAP_INTERVAL` (P3b experiment). QML reads its own: `MARS_UI_RELEASE_MS`,
  `MARS_UI_ALL_COLD`, `MARS_UI_KEEP_WINDOWS` (through `Shell.envInt`).

## Hands (dev profile only)

A test's keyboard and pointer inside the process: key presses, typed text, input-method
compositions (underlined, as Qt's text-input plugins style them) and pointer events delivered to
an item's window as the compositor's would be. Nothing reaches anyone's keyboard or the
compositor's focus; text input works with keyboard interactivity none because an item can hold
active focus in a window that never gets the keyboard.

## Workarounds

- `wayland.cpp`: QtWaylandClient can ask libwayland for the listener of a protocol object that
  is already gone when an output is unplugged (QTBUG-145022), which crashes; the override
  answers null. CMakeLists exports it from the binary (`--export-dynamic-symbol`) so libwayland
  resolves to it.
- CMakeLists adds every src/ folder to the include path because Qt's generated
  qmltyperegistrations includes the headers by their base names.

## Process (main.cpp)

- One ui per profile: an flock'd `ui.pid` in core's directory; the lock goes with the process, so
  no stale file keeps a new one out. `--app settings` is the Settings window as a process of its
  own (core starts it, `--socket` its own): its lock is `settings.pid` beside the socket, it loads
  `SettingsApp` instead of `Main`, its app id is `dev.marsian.settings` (dev: `.next-dev` added,
  as the shell's), and it exits when its window closes, so a closed Settings holds no memory at
  all. A dev ui given `--socket` keeps it beside that socket, so two builders' dev uis on their
  own dev cores run side by side.
- Set before QGuiApplication (the toolkit test's memory fixes): no client-side decorations
  (QtWayland would still load the decoration plugin and its fonts), the threaded render loop,
  no depth/stencil buffers, 512 px glyph atlases. Native text rendering is the sharpest at
  scale 1.6. No platform theme: everything is styled here. LD_PRELOAD and PYTHONPATH are
  dropped (Qt's plugins read them; core spawns everything).
- Signals end it with `QCoreApplication::exit`, not `quit()`: Qt 6's quit first asks every
  window to close, and an AppSurface refuses (closing it only hides it), which cancelled the
  quit.

## QML hot reload (qmlhotreload.cpp)

Dev only, for a live trial UI that must not restart: run with `MARS_UI_QML_DIR=<repo>/ui/qml`.
The module is mirrored into a temp import path (symlinks to the folder's files plus generated
qmldirs), so the design module and singletons resolve as usual; a watcher on the folder (paths re-added after each change, since editors replace files) clears
the component cache after 150 ms and builds a fresh Main; when that fails the error is logged
(`qml error:`) and the old one keeps running, when it works the old Main is deleted (open panels
close, the bar is rebuilt). A new .qml file needs a restart (the mirror is built at start). C++ singletons and Tokens/Tip keep their instance until a restart.
Each reload logs `qml: reloaded after <file>`.

## Our own lock (SessionLock, LockSurface)

- ext-session-lock-v1 through QtWaylandClient's private shell-integration API: a
  `QWaylandShellIntegrationTemplate` for the manager, a `QWaylandShellSurface` that asks
  `get_lock_surface(surface, output)`, acks each configure, sizes the window from it
  (`resizeFromApplyConfigure`) and reports itself exposed only after the first one. The window
  is created, given the integration (`QWaylandWindow::setShellIntegration`), then shown: the
  shell surface is made at show. `commitSurfaceRole` is false: the compositor configures a lock
  surface without a commit.
- One `LockSurface` per output, each its own QQuickWindow, made when the lock is asked for and
  deleted after unlock. A lock surface can be added while locked (a plugged-in screen). The
  window takes the screen's whole geometry, not only its size: at (0,0) Qt files it under the
  screen holding that point whatever `setScreen` said, and the lock surface is then asked for
  on that output (seen: a plugged-in screen showed the "lock surface missing" picture).
- Hyprland 0.57 (measured in a nested Hyprland, 2026-11-20): until our surfaces have drawn on
  every output it keeps drawing the desktop and its layers, then sends `locked` and draws only
  the lock (black under it). So whatever was on screen stays until our first frame: no black
  frame. A lock that draws nothing for `misc:lockdead_screen_delay` (1 s) gets the red "lock
  died" screen at the next redraw. After `unlock_and_destroy` the next frame is the desktop with
  every layer that has a buffer, an overlay mapped while locked included.
- If the ui dies while locked the session stays locked (the lock-died screen). A new lock is
  refused unless `misc:allow_session_lock_restore` is on (hypr's looknfeel.lua); with it, the
  next locker takes over, even from one still alive. A ui that starts while the compositor is
  locked (`session.compositor_locked`) locks at once (qml/lock).
- By hand, from a tty: `hyprctl --instance 0 eval 'hl.clear_crashed_lockscreen()'` clears the
  lock-died screen.

## Pasted pictures

- `Shell.pastedPicture()` saves the clipboard's picture for a chat box to attach (inbox
  `PastedFiles`). It keeps the source's own bytes in the first of png, jpeg, gif or webp the
  source offers, in its order, so a GIF stays animated; only a picture offered in no such type
  is encoded as PNG. Files go to `~/.cache/mars/pasted` as `Pasted DATE TIME.EXT`, and each save
  removes the ones older than 24 h (a message is sent long before; a mail draft keeps its own
  copy on the server).
