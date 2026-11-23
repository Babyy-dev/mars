-- mars-swipe: the three-finger workspace swipe follows the fingers, settles with a spring
-- that keeps their speed, rubber-bands at the ends and can be caught mid-flight.
-- Rebuild after a Hyprland update: make -C ~/stow/src/mars-swipe install
hl.plugin.load(os.getenv("HOME") .. "/.local/share/mars/plugins/mars-swipe.so")

local loaded = false
for _, p in pairs(hl.get_loaded_plugins()) do
    loaded = loaded or p.name == "mars-swipe"
end
if not loaded then
    return
end

hl.config({
    plugin = {
        mars_swipe = {
            enabled = true,
            response = 0.32, -- s; spring period
            damping_ratio = 0.83, -- 1 = no overshoot
            projection = 0.15, -- s of release speed added before deciding
            stretch = 0.05, -- farthest past an end, share of the screen
            page_mm = 32, -- finger travel per workspace
        },
    },
})
