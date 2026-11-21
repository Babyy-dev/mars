-- mars-drag: tells socket2 when a drag and drop starts and ends (marsdrag>>start,<mimes> / marsdrag>>end,<dropped|cancelled>)
-- Rebuild after a Hyprland update: make -C ~/stow/src/mars-drag install
hl.plugin.load(os.getenv("HOME") .. "/.local/share/mars/plugins/mars-drag.so")
