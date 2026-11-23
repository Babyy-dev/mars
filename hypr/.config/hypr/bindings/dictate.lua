-- Dictation (src/mars-dictate): hold the Copilot key and talk, let go and the text is
-- typed where you are. Double-tap it for hands-free: it listens until the next press. Esc
-- cancels (the daemon binds it only while a dictation is on). keyd turns the key into F24
-- (root/etc/keyd).
mars_bind_group("Dictation")
hl.bind("F24", hl.dsp.exec_cmd("mars-dictate start"), { description = "Dictate (hold)", demo = "dictate" })
-- The release must always arrive, or it keeps listening after the key is up. transparent:
-- pressing any other key while holding this one "shadows" its binds (Hyprland's way of
-- stopping a held key's binds once it's part of a combo), and a shadowed release never
-- fires. ignore_mods: Ctrl or Shift down at the moment of letting go is still letting go.
hl.bind("F24", hl.dsp.exec_cmd("mars-dictate stop"), { release = true, transparent = true, ignore_mods = true })
-- Ctrl + the key: the last dictation typed again, where you are now (it went to the wrong
-- window, or got lost)
hl.bind("CTRL + F24", hl.dsp.exec_cmd("mars-dictate again"), { description = "Type the last dictation again", demo = "dictate-again" })
-- Ctrl+Alt + the key: you fixed a word it got wrong, selected your fix: learn it. Fixes are
-- learned on their own where the app lets them be seen; VS Code and other Electron apps don't.
hl.bind("CTRL + ALT + F24", hl.dsp.exec_cmd("mars-dictate learn"), { description = "Dictation: learn the selected fix", demo = "dictate-learn" })
-- Super + the key: the Dictation window, on its History tab. With Super already down
-- keyd doesn't match its chord, so the key arrives as it is: Super+Shift+F23.
hl.bind("SUPER + SHIFT + F23", hl.dsp.exec_cmd("mars-shell toggle dictation history"), { description = "Dictation window", demo = "dictation-window" })
