-- Settings > Shortcuts lists the gestures by their ids; they aren't changed there.
mars_bind_group("Touchpad")

hl.gesture({ id = "touchpad.switch-workspace", fingers = 3, direction = "horizontal", action = "workspace",
    description = "Switch workspace", demo = "swipe-workspace" })
hl.gesture({ id = "touchpad.fullscreen", fingers = 3, direction = "up", mods = "SUPER", scale = 1.5, action = "fullscreen",
    description = "Full screen", demo = "swipe-fullscreen" })
hl.gesture({ id = "touchpad.zoom", fingers = 2, direction = "pinch", mods = "SUPER", action = "cursor_zoom", zoom_level = 1, mode = "live",
    description = "Zoom", demo = "pinch-zoom" })

-- Four-finger swipes up and down are the shell's workspace overview, three fingers down its
-- screenshot (mars-core reads the touchpad to follow the fingers): four up drags the overview
-- open, four down drags it closed, three down takes a screenshot of the screen.
-- Hyprland's gesture binds only fire once a swipe is over.
-- These two are only listed (for Settings' Shortcuts page); nothing is bound here.
mars_gesture_note({ id = "touchpad.overview", fingers = 4, direction = "up", description = "Workspace overview", demo = "swipe-overview" })
mars_gesture_note({ id = "touchpad.screenshot", fingers = 3, direction = "down", description = "Screenshot of the screen", demo = "swipe-screenshot" })
