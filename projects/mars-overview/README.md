# mars-overview

All your workspaces at once, for Hyprland. It does what the hyprexpo plugin did, but it's an ordinary app, not a plugin: if it breaks, it just closes, and Hyprland updates can't break it.

**Swipe up with four fingers** (or press **SUPER+O**):
- The current workspace zooms out into a grid of cards, one per workspace. Each card shows that workspace's real windows, captured as it opens, on your wallpaper. Behind the grid is your current screen, blurred.
- Cards are labelled like the bar, and the current one has the bar's filled pill.
- The empty card at the end (**new**) is a fresh workspace.

| do | to |
| --- | --- |
| click a card | go to that workspace (it zooms into it) |
| click a window in a card | go to it and focus that window |
| drag a window onto another card | move it there (you stay where you are) |
| swipe up again, SUPER+O, Esc, right-click, or click the background | close, zooming back into where you were |
| arrows / hjkl / Tab, then Enter | pick a card with the keyboard |
| 1–9 | go to the workspace with that label |

## How it works

- `grim -T <stableId>` captures one window through `ext-image-copy-capture`, even on a workspace that isn't shown. The current workspace's windows are captured first (about 35 ms; they're all the first frame needs), and the rest during the zoom.
- The cards are drawn by hand in one GTK widget: the wallpaper (cover-fit, like `swaybg -m fill`), then each window at its real position, with Hyprland's corner rounding.
- The blurred backdrop is rendered once into a small texture. GTK's `backdrop-filter` re-blurs the whole screen on every frame, which held the zoom to about 20 fps here.
- The first frame uploads every picture to the GPU while the card still sits exactly on the screen, and the zoom's clock starts after that frame, so no frames are skipped.
- It sits below the bar (exclusive zone 0), so the window is exactly the work area and the current card starts 1:1 on the screen. Workspace switching is instant in this setup, so the closing zoom ends on exactly what you'll see.

Settings are in `mars_overview/config.py`. The launcher is `mars/.local/share/mars/bin/mars-overview`.
