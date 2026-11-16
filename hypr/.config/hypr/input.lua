hl.config({
    input = {
        kb_layout = "us",
        kb_variant = "",
        kb_model = "",
        kb_options = "Super_L:rctrl_switch", -- ,grp:shifts_toggle
        kb_rules = "",

        repeat_rate = 40,
        repeat_delay = 600,

        follow_mouse = 1,

        sensitivity = 0.3, -- -1.0 - 1.0, 0 means no modification.

        touchpad = {
            scroll_factor = 0.4,
            natural_scroll = true,
            clickfinger_behavior = true,
        },
    },

    gestures = {
        workspace_swipe_distance = 400,
        workspace_swipe_cancel_ratio = 0.3,
    },
})


hl.gesture({ fingers = 3, direction = "up", mods = "SUPER", scale = 1.5, action = "fullscreen" })
hl.gesture({ fingers = 3, direction = "horizontal", action = "workspace" })
hl.gesture({ fingers = 2, direction = "pinch", mods = "SUPER", action = "cursor_zoom", zoom_level = 1, mode = "live" })
-- Four-finger swipes are the shell's workspace overview (mars-core reads the touchpad to follow the fingers):
-- up drags the workspace overview open, down drags it closed, or with it closed takes a
-- screenshot of the screen. Hyprland's gesture binds only fire once a swipe is over.

-- Scroll nicely in the terminal
hl.window_rule({ match = { initial_title = "Ghostty" }, scroll_touchpad = 0.8 })

-- Scroll nicely in the vscod
hl.window_rule({ match = { initial_title = "VSCodium" }, scroll_touchpad = 1.25 })
hl.window_rule({ match = { initial_class = "code-oss" }, scroll_touchpad = 1.25 })
hl.window_rule({ match = { initial_class = "Code" }, scroll_touchpad = 1.25 })
hl.window_rule({ match = { initial_class = "com.microsoft.VSCode" }, scroll_touchpad = 1.25 }) -- 1.146+
