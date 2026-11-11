-- Dictation (projects/mars-dictate): hold the Copilot key and talk, let go and the text is
-- typed where you are. Double-tap it for hands-free: it listens until the next press. Esc
-- cancels (the daemon binds it only while a dictation is on). keyd turns the key into F24
-- (root/etc/keyd).
hl.bind("F24", hl.dsp.exec_cmd("mars-dictate start"), { description = "Dictate (hold)" })
hl.bind("F24", hl.dsp.exec_cmd("mars-dictate stop"), { release = true })
-- Ctrl + the key: the last dictation typed again, where you are now (it went to the wrong
-- window, or got lost)
hl.bind("CTRL + F24", hl.dsp.exec_cmd("mars-dictate again"), { description = "Type the last dictation again" })
-- Ctrl+Alt + the key: you fixed a word it got wrong, selected your fix: learn it. Fixes are
-- learned on their own where the app lets them be seen; VS Code and other Electron apps don't.
hl.bind("CTRL + ALT + F24", hl.dsp.exec_cmd("mars-dictate learn"), { description = "Dictation: learn the selected fix" })
