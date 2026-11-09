-- Cursor size
-- hl.env("HYPRCURSOR_THEME", "catppuccin-blue")
-- hl.env("XCURSOR_THEME", "catppuccin-blue")
hl.env("XCURSOR_SIZE", "24")
hl.env("HYPRCURSOR_SIZE", "24")

-- Force all apps to use Wayland
hl.env("GDK_BACKEND", "wayland,x11,*")
hl.env("QT_QPA_PLATFORM", "wayland;xcb")
hl.env("QT_STYLE_OVERRIDE", "kvantum")
hl.env("SDL_VIDEODRIVER", "wayland")
hl.env("MOZ_ENABLE_WAYLAND", "1")
hl.env("ELECTRON_OZONE_PLATFORM_HINT", "wayland")
hl.env("OZONE_PLATFORM", "wayland")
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
