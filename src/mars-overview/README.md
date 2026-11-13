# mars-overview

All your workspaces at once, for Hyprland. It does what the hyprexpo plugin did, but it's an ordinary app, not a plugin: if it breaks, it just closes, and Hyprland updates can't break it.

**Swipe up with four fingers** (or press **SUPER+Esc**):
- The current workspace shrinks under your fingers into a grid of cards, one per workspace, while the others slide in. Let go and it finishes the way you were going: past about a third of the way, or with a quick flick, it opens; otherwise it falls back. **Swipe down** drags it closed the same way, and with it closed, four fingers down takes a screenshot of the screen. Each card shows that workspace's windows on your wallpaper, and they stay live: the current workspace's windows at up to 30 frames a second, the others' at up to 10 (`LIVE_FPS`, `LIVE_OTHERS_FPS`). Behind the grid is your screen, blurred.
- Cards are labelled like the bar, and the current one has the bar's filled pill.
- The empty card at the end (**new**) is a fresh workspace.

| do | to |
| --- | --- |
| click a card | go to that workspace (it zooms into it) |
| click a window in a card | go to it and focus that window |
| drag a window onto another card | move it there (you stay where you are) |
| swipe down, SUPER+Esc, Esc, right-click, or click the background | close, zooming back into where you were |
| arrows / hjkl / Tab, then Enter | pick a card with the keyboard |
| 1–9 | go to the workspace with that label |

## How it works

- **Swipes that follow the fingers.** Hyprland's gesture binds only fire once a swipe is over, so `touch.py` reads the touchpad's evdev device directly (your user is in the `input` group). It doesn't grab the device, and it sleeps in `read()` when the touchpad isn't touched. With fewer than four fingers down, it only searches each batch of events for "four fingers down", and then reads where the fingers are from the kernel (`EVIOCGMTSLOTS`). Ordinary pointer use costs about 0.3% of a core. Four fingers moving mostly up or down past 3 mm become a swipe, and 30 mm of travel is the whole zoom (`TRAVEL_MM`). On release, the speed over the last 80 ms decides the result. The thresholds are in `config.py`.
- **Always running, hidden.** `autostart.lua` starts it hidden at login. If it ever crashes, the next SUPER+Esc starts a new one (and opens it); swipes work again from then. The launcher just sends it SIGUSR1 (about 10 ms), so a swipe doesn't wait for Python or GTK to start. Once the swipe arrives, the screen appears in about 60 ms and the zoom starts in about 130–200 ms. `mars-overview --daemon` exits if one is already waiting.
- **Memory.** It idles at about 21 MB (PSS), nearly all of it GTK and PyGObject. The wallpaper (15 MB decoded), window pictures and PIL are all loaded per overview, in worker threads. The waiting app also avoids Python modules it doesn't need until an overview opens:
  - PyGObject imports asyncio as it loads, which pulls in about 6 MB of modules (ssl, logging, inspect...). This app never awaits GIO calls, so `__main__.py` gives gi a stand-in that loads the real asyncio only if anything asks for more.
  - No `concurrent.futures`, `dataclasses`, `pathlib` or `site` (`python -S`). `subprocess` and PIL load only during an overview. An open overview uses about 200 MB for its pictures and GPU state, and GTK keeps most of that until the process ends. So 2 seconds after closing, the app re-executes itself (same pid) and is back to its idle footprint. SIGUSR1 stays blocked across the exec, so a swipe that arrives during the restart opens it instead of killing it.
- **Redrawing while live.** While the grid is still, the background and each card are cached render nodes. A live frame then redraws only its own card, and GTK can see the rest didn't change. Measured on the same synthetic 60 fps stream: 7–9% of a core, against 45–49% when the whole grid was redrawn every frame.
- **Live current workspace.** `capture/mars-overview-capture.c` is a small Wayland client, built by `setup.sh`. For each window on your current workspace it opens an `ext-image-copy-capture` session, and the compositor copies frames into one of three GPU buffers (dmabufs, allocated with GBM). The overview shows them as GTK dmabuf textures, and once GTK is done with a frame its buffer goes back for the next one. No pixels pass through the CPU. It runs only while the overview is open, and starts as soon as it shows, so the current card is already live while your fingers drag it open.
  - **One clock (since Hyprland 0.57).** Hyprland fills a capture only when it redraws the screen, and then fills every capture waiting, whether that window is due or not. So `gpu.Pulse` ticks `LIVE_FPS` times a second: each tick shows the frames that came since the last one and changes one nearly transparent pixel in the corner, so the screen redraws exactly once per tick even when no card changed. The helper asks for a window's next frame just before the tick it's due at (`mars-overview-capture <fd> <interval ms> ...`), so that redraw fills it and no other does. Without the clock the cards froze unless something else on the screen moved; with captures asked for on every free buffer, every redraw re-rendered every window and most frames were thrown away.
  - Measured 2026-11-13, overview open over a still workspace (2 windows), 5 windows on other workspaces: exactly 30 frames a second per current window and 10 per other; Hyprland 8–9% of a core, the overview and its helpers 9%, the chip ~10 W against ~4.5 W closed. With other workspaces not live: Hyprland 8%, overview 5%, ~7.8 W. Before the clock: Hyprland 16–24%, overview 11–18%.
  - Measured on Hyprland 0.56 with a YouTube video playing: 58–60 fps. The helper uses 0.5% of a core and 22 MB (PSS, mostly shared GPU driver code). Hyprland did no measurable extra work then. The overview's own process uses about 28% of a core, which is GTK redrawing the full-screen overlay 60 times a second; with `LIVE_FPS = 30` it's 16%.
  - **Other workspaces live too (experimental, `LIVE_OTHERS` in `config.py`).** A second helper captures every other workspace's windows, at most `LIVE_OTHERS_FPS` (10) a second each, since they're only small cards. It starts once the opening zoom is done, so it can't make the zoom stutter, and exits with the overview: nothing runs while it's closed. Hyprland redraws a hidden window for every capture and reports it all as changed, so there's no skipping still windows: each one costs a little compositor and GPU time, and three full-size GPU buffers (~20MB each here, in shared RAM on this iGPU), while the overview is open. Apps that stop drawing while hidden (most browsers) still look frozen.
  - The old way, grim in a loop, managed 3 fps per window at about the same CPU. Without the helper (not built, or a window it can't capture) the overview falls back to that.
- **Pictures.** `grim -T <stableId>` captures one window, even on a workspace that isn't shown.
  - Before showing, only the whole screen is captured (one grim, about 35 ms). The zoom starts on it, so its first frame is exactly your screen, bar included. The blurred backdrop comes from the same picture.
  - Until live pictures arrive, the other cards show last time's, saved as small JPEGs in `$XDG_RUNTIME_DIR/mars-overview` (about 1 MB, in RAM, gone at logout).
  - Once the zoom is done, every window is captured once more with grim, one at a time: captures slow each other down (one alone takes about 35 ms, six together about 160 ms). That gives the other cards fresh pictures and refreshes the thumbnails. Windows on other workspaces mostly don't redraw while hidden anyway.
  - Other workspaces' windows are shrunk with PIL before upload; they're only ever shown small.
- **Drawing.** The cards are drawn by hand in one GTK widget: the wallpaper (cover-fit, like `swaybg -m fill`), then each window at its real position, with Hyprland's corner rounding.
  - The blur is rendered once into a small texture; GTK's `backdrop-filter` re-blurs the whole screen every frame (about 40 ms here).
  - The zoom's clock starts after the first frame, which is the slow one (GPU uploads), so the zoom never skips.
- **Coverage.** It covers the whole screen, bar included. On a workspace with a fullscreen window, the top strip is that window, which would otherwise stay sharp above the grid.

Settings are in `mars_overview/config.py`. The launcher is `mars/.local/share/mars/bin/mars-overview`.
