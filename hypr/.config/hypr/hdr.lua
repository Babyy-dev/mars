-- The laptop panel's colour depth and HDR (2026-11-10).
--
-- The panel is a 10-bit HDR OLED (Samsung ATNA40CU07: BT.2020, PQ, ~565 nits, a gamut
-- ~150% of sRGB). Hyprland defaults every monitor to 8 bits; here eDP runs at 10.
-- monitors.lua is per machine and rewritten by nwg-displays, and mars-clamshell
-- re-applies its rules through `hyprctl eval`, so the default goes on hl.monitor
-- itself: any eDP rule without a bitdepth gets 10. A rule that sets one wins.
-- Screenshots and screen sharing still get 8-bit frames (misc:screencopy_force_8b).

local monitor = mars_monitor_unwrapped or hl.monitor -- (wrap once: a reload may keep the Lua state)
mars_monitor_unwrapped = monitor

hl.monitor = function(rule, ...)
    if type(rule) == "table" and type(rule.output) == "string" and rule.output:match("^eDP")
        and rule.bitdepth == nil and not rule.disabled then
        rule.bitdepth = 10
    end
    return monitor(rule, ...)
end

-- Auto-HDR is off. With it on, Hyprland offers HDR to every fullscreen window, and
-- colour-managed apps (Chromium, Electron, VS Code) take it for plain SDR pages: each
-- fullscreen re-signalled the whole panel, which came out washed out, or black until the
-- app dropped out of fullscreen ("display is not in 10-bit mode" at 8 bits).
-- HDR itself works end to end (Colorspace BT2020_RGB, PQ metadata, and the panel's
-- Intel TCON gets PQ decode + BT.2020 at once), but on this panel it looks washed out
-- next to SDR: SDR shows sRGB stretched over the panel's native gamut (vivid), HDR maps
-- it accurately. sdr_max_luminance 400, sdr_min_luminance 0.005, sdr_eotf gamma22 and
-- sdrsaturation 1.3 did not change how it looked. So: SDR, 10-bit, no HDR.
hl.config({ render = { cm_auto_hdr = 0 } })
