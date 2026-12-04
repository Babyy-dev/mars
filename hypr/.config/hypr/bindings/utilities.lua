local dsp = hl.dsp

mars_bind_group("Shell")

-- A bind's exec carries no xdg-activation token, so a running Calculator asked again over the
-- bus could only turn urgent: Hyprland focuses its open window itself.
hl.bind("XF86Calculator", function()
    local open = hl.get_windows({ class = "com.marslinux.calculator" })[1]
    if open then
        hl.dispatch(dsp.focus({ window = open }))
    else
        hl.dispatch(dsp.exec_cmd("mars-app com.marslinux.calculator"))
    end
end, { description = "Calculator" })
hl.bind("SUPER + SPACE", dsp.exec_cmd("mars-shell toggle launcher"), { description = "Launch apps", demo = "launcher" })

hl.bind("CTRL + ALT + DELETE", dsp.exec_cmd("mars-shell toggle session"), { description = "Power menu", demo = "power" })
hl.bind("CTRL + SHIFT + ESCAPE", dsp.exec_cmd("mars-shell open settings activity"), { description = "What is running (Activity)", demo = "activity" })

-- The event tells mars-core to read the window's opaque prop again: shell app windows draw
-- their own see-through ground and follow it
hl.bind("SUPER + BACKSPACE", function()
    hl.dispatch(dsp.window.set_prop({ prop = "opaque", value = "toggle" }))
    hl.dispatch(dsp.event("mars-opaque"))
end, { description = "Toggle window transparency", demo = "transparency" })
hl.bind("SUPER + SHIFT + BACKSPACE", dsp.exec_cmd("mars-toggle-workspace-gaps"), { description = "Toggle workspace gaps", demo = "gaps" })
hl.bind("SUPER + S", dsp.exec_cmd("mars-toggle-nightlight"), { description = "Toggle night light", demo = "night-light" })

-- Notifications
hl.bind("SUPER + COMMA", dsp.exec_cmd("mars-shell send notifications dismiss-latest"), { description = "Dismiss last notification", demo = "dismiss" })
hl.bind("SUPER + SHIFT + COMMA", dsp.exec_cmd("mars-shell send notifications dismiss-all"), { description = "Dismiss all notifications", demo = "dismiss-all" })

mars_bind_group("Capture")
hl.bind("CTRL + SHIFT + ALT + PRINT", dsp.exec_cmd("pkill hyprpicker || hyprpicker -a"), { description = "Pick a color", demo = "color-pick" })

-- Screen freezes while you pick; pressing again cancels instead of starting another.
hl.bind("PRINT", dsp.exec_cmd("mars-screenshot region"), { description = "Screenshot region", demo = "shot-region" })
hl.bind("CTRL + PRINT", dsp.exec_cmd("mars-screenshot region --clipboard"), { description = "Screenshot region to clipboard", demo = "shot-region-copy" })

hl.bind("SUPER + PRINT", dsp.exec_cmd("mars-screenshot window"), { description = "Screenshot window", demo = "shot-window" })
hl.bind("CTRL + SUPER + PRINT", dsp.exec_cmd("mars-screenshot window --clipboard"),
    { description = "Screenshot window to clipboard", demo = "shot-window-copy" })

hl.bind("SHIFT + PRINT", dsp.exec_cmd("mars-toggle-screen-record"), { description = "Record the screen", demo = "record" })
hl.bind("CTRL + SHIFT + PRINT", dsp.exec_cmd("mars-toggle-screen-record --clipboard"), { description = "Record the screen to clipboard", demo = "record-copy" })

-- hl.bind("SUPER + SHIFT + PRINT", dsp.exec_cmd("mars-toggle-screen-record"))

mars_bind_group("Shell")
hl.bind("SUPER + V", dsp.exec_cmd("mars-shell toggle clipboard"), { description = "Clipboard history", demo = "clipboard" })
hl.bind("SUPER + period", dsp.exec_cmd("mars-emoji"), { description = "Emoji picker", demo = "emoji" })
hl.bind("SUPER + A", dsp.exec_cmd("mars-shell toggle lens"), { description = "Circle to search", demo = "lens" })

hl.bind("SUPER + Q", dsp.exec_cmd("mars-shell toggle notifications"), { description = "Notifications", demo = "notifications" })

hl.bind("SUPER + SHIFT + SPACE", dsp.exec_cmd("mars-shell send bar toggle"), { description = "Hide or show the bar", demo = "bar" })

hl.bind("SUPER + SHIFT + R", dsp.exec_cmd("~/stow/setup.sh"), { description = "Apply dotfiles updates (setup.sh)", demo = "setup" })
