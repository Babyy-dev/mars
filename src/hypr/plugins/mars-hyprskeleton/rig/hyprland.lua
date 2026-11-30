local slow = tonumber(os.getenv("RIG_SLOW") or "1")
local theme = dofile(os.getenv("HOME") .. "/.config/mars/theme/hypr.lua")

hl.monitor({ output = "HEADLESS-1", mode = (os.getenv("RIG_MODE") or "1920x1080") .. "@60", position = "0x0", scale = os.getenv("RIG_SCALE") or "1" })
hl.monitor({ output = "HEADLESS-2", mode = "1920x1080@60", position = "1920x0", scale = "1" })
hl.monitor({ output = "", disabled = true })
hl.config({
    general = {
        gaps_in = 5, gaps_out = 20, border_size = 2, layout = "dwindle",
        col = {
            active_border = { colors = { theme.fg, theme.border_glow }, angle = 45 },
            inactive_border = theme.border_inactive,
        },
    },
    decoration = { rounding = 12, blur = { enabled = true, size = 8, passes = 2 } },
    animations = { enabled = os.getenv("RIG_ANIM") ~= "0" },
    dwindle = { preserve_split = true, force_split = 2 },
    misc = { disable_hyprland_logo = true, disable_splash_rendering = true, background_color = "rgba(1E2326FF)" },
    cursor = { inactive_timeout = 1 },
    debug = { disable_logs = false, enable_stdout_logs = true },
})
hl.curve("easeOutQuint", { type = "bezier", points = { { 0.23, 1 }, { 0.32, 1 } } })
hl.curve("easeInCubic", { type = "bezier", points = { { 0.32, 0 }, { 0.67, 0 } } })
hl.curve("almostLinear", { type = "bezier", points = { { 0.5, 0.5 }, { 0.75, 1 } } })
hl.curve("quick", { type = "bezier", points = { { 0.15, 0 }, { 0.1, 1 } } })
hl.animation({ leaf = "global", enabled = true, speed = 10 * slow, bezier = "default" })
hl.animation({ leaf = "border", enabled = true, speed = 5.39 * slow, bezier = "easeOutQuint" })
hl.animation({ leaf = "windows", enabled = true, speed = 4.79 * slow, bezier = "easeOutQuint" })
hl.animation({ leaf = "windowsIn", enabled = true, speed = 4.1 * slow, bezier = "easeOutQuint", style = "popin 87%" })
hl.animation({ leaf = "windowsOut", enabled = true, speed = 1.6 * slow, bezier = "easeInCubic", style = "popin 87%" })
hl.animation({ leaf = "fadeIn", enabled = true, speed = 1.73 * slow, bezier = "almostLinear" })
hl.animation({ leaf = "fadeOut", enabled = true, speed = 1.46 * slow, bezier = "almostLinear" })
hl.animation({ leaf = "fade", enabled = true, speed = 3.03 * slow, bezier = "quick" })
hl.animation({ leaf = "workspaces", enabled = true, speed = 2.6 * slow, bezier = "easeOutQuint", style = "slidefade 15%" })
hl.window_rule({ name = "floaty", match = { class = "floaty" }, float = true, size = "400 300" })
hl.window_rule({ name = "nomax", match = { class = ".*" }, suppress_event = "maximize fullscreen" })
hl.window_rule({ name = "fl-center", match = { class = "^fl\\.center$" }, float = true, center = true, size = { 700, 500 } })
hl.window_rule({ name = "fl-expr", match = { class = "^fl\\.expr$" }, float = true, center = true, size = "monitor_w*0.5 monitor_h*0.5" })
hl.window_rule({ name = "fl-move", match = { class = "^fl\\.move$" }, float = true, size = { 600, 400 }, move = "monitor_w-window_w-60 80" })
hl.window_rule({ name = "fl-ws", match = { class = "^fl\\.ws$", workspace = "2" }, float = true, center = true, size = { 500, 400 } })
hl.window_rule({ name = "fl-title", match = { class = "^fl\\.title$", title = "^x$" }, float = true })
hl.window_rule({ name = "fl-win", match = { class = "^fl\\.win$" }, float = true, center = true, size = "window_w window_h" })
hl.window_rule({ name = "fl-cursor", match = { class = "^fl\\.cursor$" }, float = true, size = { 400, 300 }, move = "cursor_x cursor_y" })
hl.window_rule({ name = "fl-full", match = { class = "^fl\\.full$" }, fullscreen = true })
hl.window_rule({ name = "fl-edge", match = { class = "^fl\\.edge$" }, float = true, size = { 400, 300 }, move = "0 0" })
hl.window_rule({ name = "fl-settings", match = { class = "^fl\\.settings$" }, float = true, center = true, size = { 1180, 860 } })
