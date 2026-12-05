-- The Apps shortcuts, then every other bindings file. Each described bind carries a permanent
-- `id` (shortcuts.lua); the user's own shortcuts are bound last.

mars_bind_group("Apps")

hl.bind({ "SUPER + RETURN", "SUPER + T" }, hl.dsp.exec_cmd("mars-app -t"), { id = "app.terminal", description = "Terminal", demo = "open-terminal" })
hl.bind("SUPER + F", hl.dsp.exec_cmd("mars-app -m inode/directory"), { id = "app.files", description = "File manager", demo = "open-files" })
hl.bind("SUPER + B", hl.dsp.exec_cmd("mars-app -m x-scheme-handler/http"), { id = "app.browser", description = "Web browser", demo = "open-browser" })
hl.bind("SUPER + C", hl.dsp.exec_cmd("mars-shell open messages"), { id = "app.inbox", description = "Inbox", demo = "open-chat" })
hl.bind("SUPER + X", hl.dsp.exec_cmd("mars-app bitwarden"), { id = "app.passwords", description = "Bitwarden", demo = "open-vault" })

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

-- last: the user's own shortcuts, then what went wrong with the user's changes, to the error bar
mars_bind_added()
if mars_shortcuts_problem then error(mars_shortcuts_problem, 0) end
