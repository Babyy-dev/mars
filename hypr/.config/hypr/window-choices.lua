-- Settings > Windows. mars-core runs this file again (hyprctl eval dofile) after each change,
-- so a choice applies at once; at load it keeps them across reloads and logins.
local chosen = dofile(os.getenv("HOME") .. "/.config/hypr/mars-settings.lua")("windows")

local spacings = {
    none = { inner = 0, outer = 0 },
    compact = { inner = 3, outer = 8 },
    roomy = { inner = 6, outer = 16 },
}
local spacing = spacings[chosen.spacing] or spacings.compact

hl.config({
    general = {
        gaps_in = spacing.inner,
        gaps_out = spacing.outer,
    },
    input = {
        follow_mouse = chosen.focus_follows_pointer == false and 0 or 1,
    },
})

-- the plugin's options exist only once it is loaded (mars-press.lua)
if hl.plugin.mars_press then
    hl.config({ plugin = { mars_press = { enabled = chosen.press ~= false } } })
end
