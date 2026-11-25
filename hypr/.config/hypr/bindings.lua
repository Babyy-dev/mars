-- Deprecated bindings file. New installations include everything directly.

local terminal = "ghostty +new-window"
local fileManager = "mars-core-ctl call explorer.show"
local browser = "mars-app zen:new-window"

mars_bind_group("Apps")

hl.bind("SUPER + RETURN", hl.dsp.exec_cmd("mars-app com.mitchellh.ghostty:new-window"), { description = "Terminal", demo = "open-terminal" })
hl.bind("SUPER + T", hl.dsp.exec_cmd("mars-app com.mitchellh.ghostty:new-window"), { description = "Terminal" })
hl.bind("SUPER + F", hl.dsp.exec_cmd(fileManager), { description = "File manager", demo = "open-files" })
hl.bind("SUPER + B", hl.dsp.exec_cmd(browser), { description = "Web browser", demo = "open-browser" })
hl.bind("SUPER + C", hl.dsp.exec_cmd("mars-shell open messages"), { description = "Inbox", demo = "open-chat" })
hl.bind("SUPER + X", hl.dsp.exec_cmd("mars-app bitwarden"), { description = "Bitwarden", demo = "open-vault" })

-- hl.bind("SUPER + M", hl.dsp.exec_cmd(music), { description = "Music player" })
-- hl.bind("SUPER + N", hl.dsp.exec_cmd(terminal .. " -e nvim"), { description = "Neovim" })
-- hl.bind("SUPER + T", hl.dsp.exec_cmd(terminal .. " -e btop"), { description = "Top" })
-- hl.bind("SUPER + D", hl.dsp.exec_cmd(terminal .. " -e lazydocker"), { description = "Lazy Docker" })
-- hl.bind("SUPER + G", hl.dsp.exec_cmd(messenger), { description = "Messenger" })
-- hl.bind("SUPER + O", hl.dsp.exec_cmd("obsidian -disable-gpu"), { description = "Obsidian" })
-- hl.bind("SUPER + SLASH", hl.dsp.exec_cmd(passwordManager), { description = "Password manager" })

source("bindings/media")
source("bindings/tiling")
source("bindings/utilities")
source("bindings/dictate")
source("bindings/gestures")
