-- mars-caret: `hyprctl marscaret` says where the text caret is, so mars-emoji (SUPER+.)
-- opens under it. Read-only plugin; source + docs: ~/stow/src/mars-caret
-- Rebuild after a Hyprland update: make -C ~/stow/src/mars-caret install
hl.plugin.load(os.getenv("HOME") .. "/.local/share/mars/plugins/mars-caret.so")
