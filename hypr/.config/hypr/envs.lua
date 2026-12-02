-- Pointer theme: the one Settings > Pointer applied, kept by mars-core as one line "NAME SIZE".
-- Until it has applied one: Adwaita at 24 as Xcursor, and no hyprcursor theme.
local pointer_theme, pointer_size = "Adwaita", "24"
local state = os.getenv("XDG_STATE_HOME")
if not state or state == "" then
    state = os.getenv("HOME") .. "/.local/state"
end
local pointer_file = io.open(state .. "/mars/pointer", "r")
if pointer_file then
    local name, size = (pointer_file:read("*l") or ""):match("^(%S+)%s+(%d+)$")
    pointer_file:close()
    if name then
        pointer_theme, pointer_size = name, size
        hl.env("HYPRCURSOR_THEME", name)
    end
end
hl.env("XCURSOR_THEME", pointer_theme)
hl.env("XCURSOR_SIZE", pointer_size)
hl.env("HYPRCURSOR_SIZE", pointer_size)

-- Toolkit backends (GDK, Qt, SDL, Electron...) are set in uwsm/.config/uwsm/env, so the
-- whole session has them, services included.
hl.env("XDG_SESSION_TYPE", "wayland")

-- for support for screen sharing (Meet, Discord,vagaira)
hl.env("XDG_CURRENT_DESKTOP", "Hyprland")
hl.env("XDG_SESSION_DESKTOP", "Hyprland")

hl.env("HYPRSHOT_DIR", "Pictures/screenshots")

hl.config({
    xwayland = {
        force_zero_scaling = true,
    },
})

-- hl.env("XCOMPOSEFILE", "~/.XCompose")
