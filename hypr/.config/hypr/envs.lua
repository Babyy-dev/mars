-- Cursor theme. Hyprland draws the shapes apps ask for (the hand on anything clickable) from
-- it; unset, it fell back to nwg-look's ~/.local/share/icons/default, which has no cursors and
-- inherits nothing, so every shape came out as the arrow.
hl.env("XCURSOR_THEME", "Adwaita")
hl.env("XCURSOR_SIZE", "24")
hl.env("HYPRCURSOR_SIZE", "24")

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
