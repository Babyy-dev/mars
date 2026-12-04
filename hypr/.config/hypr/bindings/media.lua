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

-- Keyboard backlight keys. A driver that steps the light itself sends no key for it; one
-- that sends these leaves the stepping to the desktop.
-- The Galaxy Book's own hotkey steps twice per press: mars-kbd-backlight-hotkey.service.
-- Fn+F11 (camera) and Fn+F12 (Fn lock) are ACPI-only there too: mars-fn-keys.service.
key("XF86KbdBrightnessUp", "Keyboard light up", "", "mars-osd kbd up")
key("XF86KbdBrightnessDown", "Keyboard light down", "", "mars-osd kbd down")
-- The one-key kind steps through every level, off after the brightest, as the Galaxy Book's.
key("XF86KbdLightOnOff", "Keyboard light", "", "mars-osd kbd cycle", { locked = true })

-- Touchpad keys. Keyboards that send the key as a chord hold Ctrl+Super with it (the
-- touchpad shortcut of another system): xkb reads it as XF86TouchpadToggle where udev's
-- hwdb maps it to F21 (the Galaxy Book's Fn+F5, root/etc/udev/hwdb.d), and as F24 where
-- the firmware sends F24. restore runs on every config load, which forgets the state.
key("XF86TouchpadToggle", "Toggle touchpad", "osd-touchpad", "mars-toggle-touchpad", { locked = true })
key("CTRL + SUPER + XF86TouchpadToggle", "Toggle touchpad", "osd-touchpad", "mars-toggle-touchpad", { locked = true })
key("CTRL + SUPER + F24", "Toggle touchpad", "osd-touchpad", "mars-toggle-touchpad", { locked = true })
key("XF86TouchpadOn", "Touchpad on", "osd-touchpad", "mars-toggle-touchpad on", { locked = true })
key("XF86TouchpadOff", "Touchpad off", "osd-touchpad", "mars-toggle-touchpad off", { locked = true })
hl.exec_cmd("mars-toggle-touchpad restore")

-- The camera key turns the camera apps see (mars-camera) off and on, as the Galaxy Book's
-- Fn+F11 does through mars-fn-keys. Without mars-camera (no /dev/mars-camera) it only says
-- the camera can't be switched off: a webcam it doesn't run stays live.
key("XF86WebCam", "Toggle camera", "", "mars-toggle-camera", { locked = true })

-- The screens key (Fn+F7 on many laptops, a picture of a screen) opens how the screens are
-- arranged.
key("XF86Display", "Arrange screens", "", "mars-shell open settings arrangement", {})

-- XF86RFKill (airplane mode) has no bind: the kernel's rfkill-input turns every radio off
-- and on by itself, and a bind would flip them back.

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
