-- Cursor size
-- hl.env("HYPRCURSOR_THEME", "catppuccin-blue")
-- hl.env("XCURSOR_THEME", "catppuccin-blue")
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
