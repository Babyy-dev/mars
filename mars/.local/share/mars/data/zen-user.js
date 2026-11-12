// Zen reads this at start (setup.sh links it in as every profile's user.js); it overrides
// what's in about:config each time, so change it here, not there.

// Unload background tabs when memory runs low, least recently used first, and reload them
// when clicked. On by default everywhere but Linux, where it was off: tabs only grew.
// Pinned tabs, ones playing audio and ones used in the last 10 minutes stay.
user_pref("browser.tabs.unloadOnLowMemory", true);
// "Low" = less than this % of RAM available (MemAvailable, checked every few seconds).
// The default 5% (~1.5 GB of 30) is when the system is already deep in swap; 15% unloads
// a tab before anything else has to give.
user_pref("browser.low_commit_space_threshold_percent", 15);

// Zen keeps its own 120-a-second clock instead of taking its timing from the compositor.
// On Wayland it asks the compositor for a tick per screen refresh, and each ask makes
// Hyprland redraw: a 24 fps video then had the whole screen redrawn 120 times a second.
// With its own clock Hyprland redraws only when the picture changes. Measured 2026-11-12
// with a 24 fps clip: Hyprland's CPU 12.4 % -> 7.7 % (a video player that redraws 24 times
// reads 7.0 %), the chip 4.7 W -> 4.1 W. Pages still animate 120 times a second (counted
// with requestAnimationFrame: 120.0, worst gap 9.2 ms against 9.0 before).
// The first setting alone would fall back to 60; the second is this panel's rate, and on
// a slower screen it only means Zen ticks more often than the screen shows.
user_pref("widget.wayland.vsync.enabled", false);
user_pref("layout.frame_rate", 120);
