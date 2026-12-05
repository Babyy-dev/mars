-- Dictation (src/mars-dictate): hold the Copilot key and talk, let go and the text is
-- typed where you are. Double-tap it for hands-free: it listens until the next press. Esc
-- cancels (the daemon binds it only while a dictation is on).
-- The Copilot key isn't a key of its own: the firmware holds Super+Shift+F23 for as long as
-- the key is down. F23 is code:201: by keysym, xkb names it XF86TouchpadOff, so binds name
-- the code, and a plain F23 (a touchpad-off key, bindings/media.lua) stays apart by its
-- missing Super+Shift. Settings > Shortcuts lists these and keeps them as they are.
mars_bind_group("Dictation")
hl.bind("SUPER + SHIFT + code:201", hl.dsp.exec_cmd("mars-dictate start"), { id = "dictation.hold", description = "Dictate (hold)", demo = "dictate" })
-- The release must always arrive, or it keeps listening after the key is up. transparent:
-- pressing any other key while holding this one "shadows" its binds (Hyprland's way of
-- stopping a held key's binds once it's part of a combo), and a shadowed release never
-- fires. ignore_mods: the firmware lets go of Super+Shift with F23, in any order.
hl.bind("code:201", hl.dsp.exec_cmd("mars-dictate stop"), { release = true, transparent = true, ignore_mods = true })
-- Ctrl + the key: the last dictation typed again, where you are now (it went to the wrong
-- window, or got lost)
hl.bind("CTRL + SUPER + SHIFT + code:201", hl.dsp.exec_cmd("mars-dictate again"), { id = "dictation.again", description = "Type the last dictation again", demo = "dictate-again" })
-- Ctrl+Alt + the key: you fixed a word it got wrong, selected your fix: learn it. Fixes are
-- learned on their own where the app lets them be seen; VS Code and other Electron apps don't.
hl.bind("CTRL + ALT + SUPER + SHIFT + code:201", hl.dsp.exec_cmd("mars-dictate learn"), { id = "dictation.learn", description = "Dictation: learn the selected fix", demo = "dictate-learn" })
-- Alt + the key: the Dictation window, on its History tab. Not Super: Super held before the
-- key reads the same as the key alone, since the firmware sends Super itself.
hl.bind("ALT + SUPER + SHIFT + code:201", hl.dsp.exec_cmd("mars-shell toggle dictation history"), { id = "dictation.window", description = "Dictation window", demo = "dictation-window" })
