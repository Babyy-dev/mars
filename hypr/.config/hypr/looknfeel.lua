-- colors: edit ~/stow/theme/palette.toml, not here (mars-theme renders it to this file)
local mars = dofile(os.getenv("HOME") .. "/.config/mars/theme/hypr.lua")

-- local activeBorderColor = { colors = { "rgba(33ccffee)", "rgba(00ff99ee)" }, angle = 45 }
local activeBorderColor = { colors = { mars.fg, mars.border_glow }, angle = 45 }
local inactiveBorderColor = mars.border_inactive

hl.config({
    general = {
        gaps_in = 3,
        gaps_out = 8,
        border_size = 2,

        col = {
            active_border = activeBorderColor,
            inactive_border = inactiveBorderColor,
        },

        resize_on_border = false,

        -- Please see https://wiki.hypr.land/configuring/extra/tearing/ before you turn this on
        allow_tearing = false,

        -- master: use master layout instead of dwindle
        layout = "dwindle",
    },

    -- https://wiki.hypr.land/configuring/core/config-options/#decoration
    decoration = {
        rounding = 5,

        shadow = {
            enabled = true,
            range = 2,
            render_power = 2,
            color = mars.shadow,
        },

        blur = {
            enabled = true,
            size = 8,
            passes = 2,
        },
    },

    -- https://wiki.hypr.land/configuring/core/config-options/#group
    group = {
        col = {
            border_active = activeBorderColor,
            border_inactive = inactiveBorderColor,
            border_locked_active = 1,
            border_locked_inactive = 1,
        },

        groupbar = {
            font_size = 12,
            font_family = "monospace",
            font_weight_active = "ultraheavy",
            font_weight_inactive = "normal",

            indicator_height = 0,
            indicator_gap = 5,
            height = 22,
            gaps_in = 5,
            gaps_out = 0,

            text_color = "rgb(ffffff)",
            text_color_inactive = "rgba(ffffff90)",
            col = {
                active = "rgba(00000040)",
                inactive = "rgba(00000020)",
            },

            gradients = true,
            gradient_rounding = 0,
            gradient_round_only_edges = false,
        },
    },

    animations = {
        enabled = true, -- please :)
    },

    -- See https://wiki.hypr.land/configuring/layouts/dwindle-layout/ for more
    dwindle = {
        -- pseudotile = true, -- Master switch for pseudotiling. Enabling is bound to SUPER + P in bindings/tiling.lua
        preserve_split = true, -- You probably want this
        force_split = 2, -- Always split on the right
    },

    -- Avoid overly wide single-window layouts on wide screens
    -- layout = { single_window_aspect_ratio = "1 1" },

    -- See https://wiki.hypr.land/configuring/layouts/master-layout/ for more
    master = {
        new_status = "master",
    },

    -- https://wiki.hypr.land/configuring/core/config-options/#misc
    misc = {
        disable_hyprland_logo = true,
        disable_splash_rendering = true,
        focus_on_activate = true,
        anr_missed_pings = 3,
        -- no system bell: it's GTK 4's "nothing to delete / end of the list" beep (the
        -- terminals' bells don't use it; the timer alarm plays its own sound)
        bell_sound = "none",
    },

    -- https://wiki.hypr.land/configuring/core/config-options/#cursor
    cursor = {
        hide_on_key_press = true,
    },
})

-- Default animations, see https://wiki.hypr.land/configuring/core/animations/ for more

hl.curve("easeOutQuint", { type = "bezier", points = { { 0.23, 1 }, { 0.32, 1 } } })
hl.curve("easeInOutCubic", { type = "bezier", points = { { 0.65, 0.05 }, { 0.36, 1 } } })
hl.curve("linear", { type = "bezier", points = { { 0, 0 }, { 1, 1 } } })
hl.curve("almostLinear", { type = "bezier", points = { { 0.5, 0.5 }, { 0.75, 1.0 } } })
hl.curve("quick", { type = "bezier", points = { { 0.15, 0 }, { 0.1, 1 } } })
-- leaving: starts gently, then accelerates away; linear read as mechanical
hl.curve("easeInCubic", { type = "bezier", points = { { 0.32, 0 }, { 0.67, 0 } } })

hl.animation({ leaf = "global", enabled = true, speed = 10, bezier = "default" })
hl.animation({ leaf = "border", enabled = true, speed = 5.39, bezier = "easeOutQuint" })
hl.animation({ leaf = "windows", enabled = true, speed = 4.79, bezier = "easeOutQuint" })
-- hl.animation({ leaf = "windowsMove", enabled = true, speed = 2.5, bezier = "easeOutQuint" })
hl.animation({ leaf = "windowsIn", enabled = true, speed = 4.1, bezier = "easeOutQuint", style = "popin 87%" })
hl.animation({ leaf = "windowsOut", enabled = true, speed = 1.6, bezier = "easeInCubic", style = "popin 87%" })
-- hl.animation({ leaf = "windowsOut", enabled = true, speed = 3.5, bezier = "easeOutQuint", style = "popin 87%" })
hl.animation({ leaf = "fadeIn", enabled = true, speed = 1.73, bezier = "almostLinear" })
hl.animation({ leaf = "fadeOut", enabled = true, speed = 1.46, bezier = "almostLinear" })
hl.animation({ leaf = "fade", enabled = true, speed = 3.03, bezier = "quick" })
hl.animation({ leaf = "layers", enabled = true, speed = 3.81, bezier = "easeOutQuint" })
hl.animation({ leaf = "layersIn", enabled = true, speed = 4, bezier = "easeOutQuint", style = "fade" })
hl.animation({ leaf = "layersOut", enabled = true, speed = 1.5, bezier = "easeInCubic", style = "fade" })
hl.animation({ leaf = "fadeLayersIn", enabled = true, speed = 1.79, bezier = "almostLinear" })
hl.animation({ leaf = "fadeLayersOut", enabled = true, speed = 1.39, bezier = "almostLinear" })
-- a short slide with a fade, so switching has a direction without slowing it down
hl.animation({ leaf = "workspaces", enabled = true, speed = 2.6, bezier = "easeOutQuint", style = "slidefade 15%" })
