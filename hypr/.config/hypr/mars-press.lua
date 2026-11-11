-- mars-press: windows dent in a little where you click (experimental).
-- Plugin source + how to remove it: ~/stow/projects/mars-press/README.md
-- Rebuild after a Hyprland update: make -C ~/stow/projects/mars-press install
hl.plugin.load(os.getenv("HOME") .. "/.local/share/mars/plugins/mars-press.so")

-- Hyprland loads plugins after the config runs, then runs it again: its options only
-- exist on that second pass (setting them earlier is an "unknown config key" error).
local loaded = false
for _, p in pairs(hl.get_loaded_plugins()) do
    loaded = loaded or p.name == "mars-press"
end
if not loaded then
    return
end

hl.config({
    plugin = {
        mars_press = {
            enabled = true,
            right_click = true,
            touch = true, -- touchscreen taps dent too
            skip_fullscreen = true, -- leave fullscreen windows (games, videos) alone
            dent = 0.03, -- how deep the bend at the cursor is
            radius = 80, -- dent size, px
            shade = 0, -- darkening inside the dent (0 = none)
            speed = 1.2, -- >1 snappier, <1 slower
        },
    },
})
