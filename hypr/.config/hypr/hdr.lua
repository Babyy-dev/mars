-- The laptop panel: colour depth, HDR (2026-11-10) and variable refresh (2026-11-12).
--
-- The panel is a 10-bit HDR OLED (Samsung ATNA40CU07: BT.2020, PQ, ~565 nits, a gamut
-- ~150% of sRGB). Hyprland defaults every monitor to 8 bits; here eDP runs at 10.
-- monitors.lua is per machine and rewritten by Settings > Arrangement, and mars-clamshell
-- re-applies its rules through `hyprctl eval`, so the default goes on hl.monitor
-- itself: any eDP rule without a bitdepth gets 10. A rule that sets one wins.
-- Screenshots and screen sharing still get 8-bit frames (misc:screencopy_force_8b).
--
-- Variable refresh on eDP is 3, whatever the rule says (Arrangement always writes one): on
-- only while a fullscreen window says it is video or a game, off the rest of the time.
-- While it is on, the kernel refuses panel self refresh ("PSR doesn't work reliably with
-- VRR", intel_psr.c), and self refresh is what makes a still screen cheap: the panel
-- redraws from its own memory while the chip stops sending frames and powers the display
-- engine down. Measured on battery, 2026-11-12:
--   still screen   always on: chip 1.9 W, self refresh "disabled"; off: chip 0.9-1.2 W,
--                  "PSR2 enabled". A fixed 48 or 60 Hz mode saved nothing more (5.2-5.5 W
--                  whole laptop at every rate), so a still screen wants self refresh only.
--   24 fps video   fullscreen at fixed 120 Hz 10.05 W, variable refresh 9.44 W (the panel
--                  follows the video down to 48 Hz, the bottom of its 48-120 range).
-- Self refresh comes back by itself when the fullscreen window goes (checked). 2 would
-- also turn it on for a still fullscreen window, which costs self refresh for nothing.
-- mpv says "video"; browsers say nothing, so their fullscreen video stays at 120 Hz.
-- Hyprland 0.57.2 doesn't re-apply a rule whose only change is vrr (CMonitorRule::compare
-- skips it), so a change here shows from the next login, not from a reload.

local monitor = mars_monitor_unwrapped or hl.monitor -- (wrap once: a reload may keep the Lua state)
mars_monitor_unwrapped = monitor

hl.monitor = function(rule, ...)
    if type(rule) == "table" and type(rule.output) == "string" and rule.output:match("^eDP")
        and not rule.disabled then
        if rule.bitdepth == nil then
            rule.bitdepth = 10
        end
        rule.vrr = 3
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
