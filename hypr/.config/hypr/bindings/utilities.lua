local dsp = hl.dsp

mars_bind_group("Shell")

-- hl.bind("XF86Calculator", dsp.exec_cmd("gnome-calculator"), { description = "Calculator" })
hl.bind("SUPER + SPACE", dsp.exec_cmd("mars-shell toggle launcher"), { description = "Launch apps", demo = "launcher" })

hl.bind("CTRL + ALT + DELETE", dsp.exec_cmd("mars-shell toggle session"), { description = "Power menu", demo = "power" })
hl.bind("CTRL + SHIFT + ESCAPE", dsp.exec_cmd("mars-shell open settings activity"), { description = "What is running (Activity)", demo = "activity" })

hl.bind("SUPER + BACKSPACE", dsp.window.set_prop({ prop = "opaque", value = "toggle" }),
    { description = "Toggle window transparency", demo = "transparency" })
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
-- An upscaled game's overlay is gamescope's mangoapp, which never sees keys; mangohudctl reaches it.
-- Non-consuming, so MangoHud inside a game that isn't upscaled still gets Right Shift + F12 itself.
hl.bind("SHIFT + F12", dsp.exec_cmd("pgrep -x mangoapp >/dev/null && mangohudctl toggle no_display"), { description = "Hide or show the game overlay", non_consuming = true })
-- The new shell or the legacy Python one, the way back while the new one settles in
hl.bind("SUPER + SHIFT + L", dsp.exec_cmd("mars-shell-switch"), { description = "Switch to the other shell (new or legacy)", demo = "shell-switch" })

hl.bind("SUPER + SHIFT + R", dsp.exec_cmd("~/stow/setup.sh"), { description = "Apply dotfiles updates (setup.sh)", demo = "setup" })
