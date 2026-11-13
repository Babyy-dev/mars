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

// Zen takes its timing from the compositor, which is how it ships. The two lines put that
// back on machines where it was changed: a setting written from here stays in the profile
// after its line is deleted, so they say the shipped values out loud.
// Tried 2026-11-12, undone the day after: Zen's own 120-a-second clock (false and 120).
// It made a video in view cheaper (11.1 W -> 9.8 W whole laptop: per second Zen then sends
// only the video's 24 frames, not 24 frames plus ~60 empty requests to be woken at the
// next refresh). But the compositor's ticks are also the only way Zen learns its window
// is on a workspace nobody is looking at, and without them a hidden Zen never slowed
// down: pages kept animating 120 times a second with timers at full rate. Hidden with a
// video in the front tab: 6.1 W against 5.3 W, Zen at 38 % of a core against 11 %.
// Hidden is where the browser spends most of its day, so the shipped way wins.
user_pref("widget.wayland.vsync.enabled", true);
user_pref("layout.frame_rate", -1);
