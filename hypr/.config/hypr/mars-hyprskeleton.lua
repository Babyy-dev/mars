-- mars-hyprskeleton: a glass card holds the slot where a launched app's window will open
-- (mars-core reserves it at launch). Source + plan: ~/stow/src/mars-hyprskeleton
-- Rebuild after a Hyprland update: make -C ~/stow/src/mars-hyprskeleton install
local plugin = os.getenv("HOME") .. "/.local/share/mars/plugins/mars-hyprskeleton.so"
local built = io.open(plugin, "r")
if not built then
    return
end
built:close()
hl.plugin.load(plugin)

local loaded = false
for _, p in pairs(hl.get_loaded_plugins()) do
    loaded = loaded or p.name == "mars-hyprskeleton"
end
if not loaded then
    return
end

local theme = dofile(os.getenv("HOME") .. "/.config/mars/theme/hypr.lua")
hl.config({
    plugin = {
        mars_hyprskeleton = {
            bg = theme.bg,
            fg = theme.fg,
        },
    },
})
