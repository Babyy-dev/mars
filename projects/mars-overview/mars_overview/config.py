"""Settings. Plain constants: one place, tracked in git."""

from pathlib import Path

APP_ID = "dev.marsian.overview"
NAMESPACE = "mars-overview"  # layer-shell namespace (hyprland layerrules match on it)

# Shown even while empty, like the bar's persistent-workspaces.
PERSISTENT = range(1, 6)

COLORS_CSS = Path.home() / ".config/mars/theme/colors.css"
WALLPAPER = Path.home() / ".config/mars/theme/wallpaper"
WAYBAR_CONFIG = Path.home() / ".config/waybar/config.jsonc"

OPEN_MS = 260   # zoom out from the current workspace
CLOSE_MS = 240  # zoom into the chosen one
CAPTURE_WAIT_S = 0.3  # show the overview by then even if the screen capture hasn't answered
LIVE_CYCLE_S = 0.3    # while open, each window's picture is refreshed about this often
RESPAWN_S = 2.0       # idle this long after closing, restart fresh (memory back to ~43MB)
