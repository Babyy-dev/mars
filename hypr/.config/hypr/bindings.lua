-- Deprecated bindings file. New installations include everything directly.

-- a new window of the default app for a type, its new-…window action when it has one
local function newWindowOf(mime)
    return [[mars-core-ctl call handlers.new_window '{"mime":"]] .. mime
        .. [[","token":"'"${XDG_ACTIVATION_TOKEN:-}"'"}']]
end

mars_bind_group("Apps")

hl.bind("SUPER + RETURN", hl.dsp.exec_cmd("mars-app -t"), { description = "Terminal", demo = "open-terminal" })
hl.bind("SUPER + T", hl.dsp.exec_cmd("mars-app -t"), { description = "Terminal" })
hl.bind("SUPER + F", hl.dsp.exec_cmd(newWindowOf("inode/directory")), { description = "File manager", demo = "open-files" })
hl.bind("SUPER + B", hl.dsp.exec_cmd(newWindowOf("x-scheme-handler/https")), { description = "Web browser", demo = "open-browser" })
hl.bind("SUPER + C", hl.dsp.exec_cmd("mars-shell open messages"), { description = "Inbox", demo = "open-chat" })
hl.bind("SUPER + X", hl.dsp.exec_cmd("mars-app bitwarden"), { description = "Bitwarden", demo = "open-vault" })

-- hl.bind("SUPER + M", hl.dsp.exec_cmd(music), { description = "Music player" })
-- hl.bind("SUPER + N", hl.dsp.exec_cmd("mars-app -- xdg-terminal-exec nvim"), { description = "Neovim" })
-- hl.bind("SUPER + T", hl.dsp.exec_cmd("mars-app -- xdg-terminal-exec btop"), { description = "Top" })
-- hl.bind("SUPER + D", hl.dsp.exec_cmd("mars-app -- xdg-terminal-exec lazydocker"), { description = "Lazy Docker" })
-- hl.bind("SUPER + G", hl.dsp.exec_cmd(messenger), { description = "Messenger" })
-- hl.bind("SUPER + O", hl.dsp.exec_cmd("obsidian -disable-gpu"), { description = "Obsidian" })
-- hl.bind("SUPER + SLASH", hl.dsp.exec_cmd(passwordManager), { description = "Password manager" })

source("bindings/media")
source("bindings/tiling")
source("bindings/utilities")
source("bindings/dictate")
source("bindings/gestures")
