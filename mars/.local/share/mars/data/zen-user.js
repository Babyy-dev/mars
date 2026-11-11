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
