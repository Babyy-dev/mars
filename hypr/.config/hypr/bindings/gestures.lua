mars_bind_group("Touchpad")

hl.gesture({ fingers = 3, direction = "horizontal", action = "workspace",
    description = "Switch workspace", demo = "swipe-workspace" })
hl.gesture({ fingers = 3, direction = "up", mods = "SUPER", scale = 1.5, action = "fullscreen",
    description = "Full screen", demo = "swipe-fullscreen" })
hl.gesture({ fingers = 2, direction = "pinch", mods = "SUPER", action = "cursor_zoom", zoom_level = 1, mode = "live",
    description = "Zoom", demo = "pinch-zoom" })

-- Four-finger swipes are the shell's workspace overview (mars-core reads the touchpad to follow the fingers):
-- up drags the workspace overview open, down drags it closed, or with it closed takes a
-- screenshot of the screen. Hyprland's gesture binds only fire once a swipe is over.
-- These two are only listed (for Settings' Shortcuts page); nothing is bound here.
mars_gesture_note({ fingers = 4, direction = "up", description = "Workspace overview", demo = "swipe-overview" })
-- With the overview open, the same swipe closes it instead.
mars_gesture_note({ fingers = 4, direction = "down", description = "Screenshot of the screen", demo = "swipe-screenshot" })
