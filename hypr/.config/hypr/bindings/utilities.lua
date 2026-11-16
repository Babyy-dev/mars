local dsp = hl.dsp

-- hl.bind("XF86Calculator", dsp.exec_cmd("gnome-calculator"), { description = "Calculator" })
hl.bind("SUPER + SPACE", dsp.exec_cmd("mars-shell toggle launcher"), { description = "Launch apps" })

hl.bind("SUPER + BACKSPACE", dsp.window.set_prop({ prop = "opaque", value = "toggle" }),
    { description = "Toggle window transparency" })
hl.bind("SUPER + SHIFT + BACKSPACE", dsp.exec_cmd("mars-toggle-workspace-gaps"), { description = "Toggle workspace gaps" })
hl.bind("SUPER + S", dsp.exec_cmd("mars-toggle-hyprsunset"), { description = "Toggle night light (hyprsunset)" })

-- Notifications
hl.bind("SUPER + COMMA", dsp.exec_cmd("mars-shell send notifications dismiss-latest"), { description = "Dismiss last notification" })
hl.bind("SUPER + SHIFT + COMMA", dsp.exec_cmd("mars-shell send notifications dismiss-all"), { description = "Dismiss all notifications" })

-- -- Captures
hl.bind("CTRL + SHIFT + ALT + PRINT", dsp.exec_cmd("pkill hyprpicker || hyprpicker -a"), { description = "Pick a color" })

-- Screen freezes while you pick; pressing again cancels instead of starting another.
hl.bind("PRINT", dsp.exec_cmd("mars-screenshot region"), { description = "Screenshot region" })
hl.bind("CTRL + PRINT", dsp.exec_cmd("mars-screenshot region --clipboard"), { description = "Screenshot region to clipboard" })

hl.bind("SUPER + PRINT", dsp.exec_cmd("mars-screenshot window"), { description = "Screenshot window" })
hl.bind("CTRL + SUPER + PRINT", dsp.exec_cmd("mars-screenshot window --clipboard"),
    { description = "Screenshot window to clipboard" })

hl.bind("SHIFT + PRINT", dsp.exec_cmd("mars-toggle-screen-record"), { description = "Record the screen" })
hl.bind("CTRL + SHIFT + PRINT", dsp.exec_cmd("mars-toggle-screen-record --clipboard"), { description = "Record the screen to clipboard" })

-- hl.bind("SUPER + SHIFT + PRINT", dsp.exec_cmd("mars-toggle-screen-record"))

hl.bind("SUPER + V", dsp.exec_cmd("mars-shell toggle clipboard"), { description = "Clipboard history" })
hl.bind("SUPER + period", dsp.exec_cmd("mars-emoji"), { description = "Emoji picker" })
hl.bind("SUPER + A", dsp.exec_cmd("mars-shell toggle lens"), { description = "Circle to search" })

hl.bind("SUPER + Q", dsp.exec_cmd("mars-shell toggle notifications"), { description = "Notifications" })

hl.bind("SUPER + SHIFT + SPACE", dsp.exec_cmd("mars-shell send bar toggle"), { description = "Hide or show the bar" })
-- The new shell or the legacy Python one, the way back while the new one settles in
hl.bind("SUPER + SHIFT + L", dsp.exec_cmd("mars-shell-switch"), { description = "Switch to the other shell (new or legacy)" })

hl.bind("SUPER + SHIFT + R", dsp.exec_cmd("~/stow/setup.sh"), { description = "Apply dotfiles updates (setup.sh)" })
