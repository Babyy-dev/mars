"""Settings. Plain constants: one place, tracked in git. Paths are plain strings: pathlib
would cost the app ~0.7MB while it waits in the background."""

import os

APP_ID = "dev.marsian.overview"
NAMESPACE = "mars-overview"  # layer-shell namespace (hyprland layerrules match on it)

# Shown even while empty, like the bar's persistent-workspaces.
PERSISTENT = range(1, 6)
# Workspace labels, as the bar shows them (mars-shell's panels/bar/panel.py LABELS): ws 1
# is home, the rest count from 1; past 10, LABEL_OTHER.
LABELS = {1: "\uf405", **{i: str(i - 1) for i in range(2, 11)}}
LABEL_OTHER = "\uea71"

COLORS_CSS = os.path.expanduser("~/.config/mars/theme/colors.css")
WALLPAPER = os.path.expanduser("~/.config/mars/theme/wallpaper")

OPEN_MS = 260   # zoom out from the current workspace
CLOSE_MS = 240  # zoom into the chosen one
CAPTURE_WAIT_S = 0.3  # show the overview by then even if the screen capture hasn't answered
LIVE_CYCLE_S = 0.3    # without the GPU helper: how often grim refreshes the current windows
LIVE_FPS = 30         # with it: the most frames a second a live window gets
# Other workspaces' windows live too (experimental), through a second helper started once
# the zoom is done. Hyprland redraws a hidden window for every capture, changed or not, so
# each costs compositor and GPU time while the overview is open (never while it's closed).
LIVE_OTHERS = True
LIVE_OTHERS_FPS = 10  # they're small cards: a lower rate is plenty, and each frame is a
                      # hidden-window redraw in Hyprland
RESPAWN_S = 2.0       # idle this long after closing, restart fresh (memory back to ~21MB)

# Four-finger swipes (read from the touchpad, see touch.py)
TRAVEL_MM = 30.0   # finger travel up for the whole zoom out (the touchpad is ~80mm tall)
FLICK_MM_S = 100.0 # a release faster than this goes the way it's moving, however far it got
OPEN_AT = 0.35     # otherwise: let go past this much of the zoom and it opens
CLOSE_AT = 0.65    # ...and closing: let go below this and it closes
SHOT_MM = 10.0     # four fingers down this far (overview closed): screenshot of the screen
