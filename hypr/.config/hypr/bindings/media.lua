-- multimedia keys for volume and LCD brightness, with mars-osd's pop-up (it shows on
-- the focused monitor by itself)
mars_bind_group("Media keys")

local function key(keys, desc, demo, cmd, opts)
    opts = opts or { repeating = true, locked = true }
    opts.description = desc
    opts.demo = demo
    hl.bind(keys, hl.dsp.exec_cmd(cmd), opts)
end

key("XF86AudioMute", "Mute", "osd-mute", "mars-osd volume mute")
key("XF86AudioMicMute", "Mute microphone", "osd-mic", "mars-osd mic mute")

key("XF86AudioRaiseVolume", "Volume up", "osd-volume-up", "mars-osd volume up")
key("XF86AudioLowerVolume", "Volume down", "osd-volume-down", "mars-osd volume down")
key("ALT + XF86AudioRaiseVolume", "Volume up precise", "osd-volume-up", "mars-osd volume +1")
key("ALT + XF86AudioLowerVolume", "Volume down precise", "osd-volume-down", "mars-osd volume -1")

key("XF86MonBrightnessUp", "Brightness up", "osd-brightness-up", "mars-osd brightness up")
key("XF86MonBrightnessDown", "Brightness down", "osd-brightness-down", "mars-osd brightness down")
key("ALT + XF86MonBrightnessUp", "Brightness up precise", "osd-brightness-up", "mars-osd brightness +1")
key("ALT + XF86MonBrightnessDown", "Brightness down precise", "osd-brightness-down", "mars-osd brightness -1")

-- Keyboard backlight hotkey never reaches Hyprland (the samsung_galaxybook driver
-- swallows it); mars-kbd-backlight-hotkey.service fixes its double-stepping.
-- Fn+F11 (camera) and Fn+F12 (Fn lock) are ACPI-only too: mars-fn-keys.service.

-- Fn+F5 arrives as F21 (root/etc/udev/hwdb.d/90-mars-keyboard.hwdb: keyd can't pass
-- the real touchpad keys). The firmware holds Ctrl+Super with it (Windows' touchpad
-- shortcut). restore runs on every config load, which forgets it.
key("CTRL + SUPER + XF86TouchpadToggle", "Toggle touchpad", "osd-touchpad", "mars-toggle-touchpad", { locked = true })
hl.exec_cmd("mars-toggle-touchpad restore")

-- Requires playerctl
key("XF86AudioNext", "Next track", "media-next", "mars-osd player next", { locked = true })
key("XF86AudioPause", "Pause", "media-play", "mars-osd player play-pause", { locked = true })
key("XF86AudioPlay", "Play", "media-play", "mars-osd player play-pause", { locked = true })
key("XF86AudioPrev", "Previous track", "media-previous", "mars-osd player previous", { locked = true })

-- Lid: suspend, or clamshell mode when an external monitor is connected.
-- mars-clamshell reads the real lid state, so both edges run the same thing.
hl.bind("switch:on:Lid Switch", hl.dsp.exec_cmd("mars-clamshell lid"), { locked = true })
hl.bind("switch:off:Lid Switch", hl.dsp.exec_cmd("mars-clamshell lid"), { locked = true })
-- key("SUPER + XF86AudioMute", "Switch audio output", "omarchy-cmd-audio-switch", { locked = true })

-- Power key -> suspend (hypridle locks before sleep). logind would power off by
-- default; autostart.lua holds a handle-power-key inhibitor so it ignores the key.
hl.bind("XF86PowerOff", hl.dsp.exec_cmd("mars-sleep"), { locked = true, description = "Sleep", demo = "sleep" })
