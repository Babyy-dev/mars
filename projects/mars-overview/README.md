# mars-overview

All your workspaces at once, for Hyprland. It does what the hyprexpo plugin did, but it's an ordinary app, not a plugin: if it breaks, it just closes, and Hyprland updates can't break it.

**Swipe up with four fingers** (or press **SUPER+Esc**):
- The current workspace zooms out into a grid of cards, one per workspace. Each card shows that workspace's windows on your wallpaper, and they stay live (each refreshes about 3–4 times a second). Behind the grid is your screen, blurred.
- Cards are labelled like the bar, and the current one has the bar's filled pill.
- The empty card at the end (**new**) is a fresh workspace.

| do | to |
| --- | --- |
| click a card | go to that workspace (it zooms into it) |
| click a window in a card | go to it and focus that window |
| drag a window onto another card | move it there (you stay where you are) |
| swipe up again, SUPER+Esc, Esc, right-click, or click the background | close, zooming back into where you were |
| arrows / hjkl / Tab, then Enter | pick a card with the keyboard |
| 1–9 | go to the workspace with that label |

## How it works

- **Always running, hidden.** It starts hidden at login (`mars-overview --daemon` in `hypr/autostart.conf`). The launcher just sends it SIGUSR1 (about 10 ms), so a swipe doesn't wait for Python or GTK to start. Once the swipe arrives, the screen appears in about 60 ms and the zoom starts in about 130–200 ms.
- **Memory.** It idles at about 43 MB (PSS). An open overview uses about 250 MB for its window pictures and GPU state, and GTK keeps most of that until the process ends. So 2 seconds after closing, the app re-executes itself (same pid) and is back to about 43 MB. SIGUSR1 stays blocked across the exec, so a swipe that arrives during the restart opens it instead of killing it.
- **Pictures.** `grim -T <stableId>` captures one window, even on a workspace that isn't shown.
  - Before showing, only the whole screen is captured (one grim, about 35 ms). The zoom starts on it, so its first frame is exactly your screen, bar included. The blurred backdrop comes from the same picture.
  - Until live pictures arrive, the other cards show last time's, saved as small JPEGs in `$XDG_RUNTIME_DIR/mars-overview` (about 1 MB, in RAM, gone at logout).
  - Once the zoom is done, windows are captured again one at a time for as long as it's open. Captures slow each other down: one alone takes about 35 ms, six together about 160 ms.
  - Other workspaces' windows are shrunk with PIL before upload; they're only ever shown small.
- **Drawing.** The cards are drawn by hand in one GTK widget: the wallpaper (cover-fit, like `swaybg -m fill`), then each window at its real position, with Hyprland's corner rounding.
  - The blur is rendered once into a small texture; GTK's `backdrop-filter` re-blurs the whole screen every frame (about 40 ms here).
  - The zoom's clock starts after the first frame, which is the slow one (GPU uploads), so the zoom never skips.
- **Coverage.** It covers the whole screen, bar included. On a workspace with a fullscreen window, the top strip is that window, which would otherwise stay sharp above the grid.

Settings are in `mars_overview/config.py`. The launcher is `mars/.local/share/mars/bin/mars-overview`.
