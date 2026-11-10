-- Runs once, at login (hyprlang's exec-once). setup.sh starts mars daemons added here since
-- login: it looks for lines of the form hl.exec_cmd("uwsm-app -- mars-...").
hl.on("hyprland.start", function()
    hl.exec_cmd("zsh")

    hl.exec_cmd("uwsm-app -- hypridle")
    hl.exec_cmd('systemd-inhibit --what=handle-power-key --who=Hyprland --why="Power key bound in bindings/media.lua" sleep infinity')
    hl.exec_cmd('systemd-inhibit --what=handle-lid-switch --who=Hyprland --why="Lid handled by mars-clamshell" sleep infinity')
    hl.exec_cmd("uwsm-app -- mars-clamshell watch")
    hl.exec_cmd("uwsm-app -- swaync")
    hl.exec_cmd("uwsm app -- waybar")
    -- Waits hidden, so the workspace overview (four-finger swipe up) opens quickly
    hl.exec_cmd("uwsm-app -- mars-overview --daemon")
    -- Waits hidden too, so the emoji picker (SUPER+.) opens in one frame
    hl.exec_cmd("uwsm-app -- mars-emoji --daemon")
    -- The panels' one resident process (projects/mars-shell): power menu, battery panel,
    -- clipboard history open in a frame or two because GTK is already running
    hl.exec_cmd("uwsm-app -- mars-shell --daemon")
    -- Lets apps report their text caret, so mars-emoji opens under it (projects/mars-caret)
    hl.exec_cmd("uwsm-app -- mars-caret")
    -- hl.exec_cmd("uwsm app -- kidex")
    hl.exec_cmd("hyprsunset")
    -- The volume/brightness pop-up; waits hidden
    hl.exec_cmd("uwsm-app -- mars-osd --daemon")
    -- hl.exec_cmd("uwsm-app -- wispr-flow")
    hl.exec_cmd("uwsm-app -- swaybg -i ~/.config/mars/theme/wallpaper -m fill")

    hl.exec_cmd("systemctl enable --user app-com.mitchellh.ghostty.service")
    hl.exec_cmd("uwsm-app -- anyrun daemon")

    hl.exec_cmd("cliphist wipe; wl-paste --watch cliphist store")
    -- DISABLED 2026-08-03 (fix-hangs): `hyprpm update` runs `sudo make installheaders`
    -- at login. Hyprland's process group is a *background* group on tty1, so sudo's
    -- password read triggers SIGTTIN -> the whole session freezes (the "1-in-3" hang).
    -- No hyprpm plugins are installed, so these did nothing but freeze the machine.
    -- If you ever add plugins, run `hyprpm update && hyprpm reload` MANUALLY from a
    -- real terminal after Hyprland/kernel upgrades -- never from autostart.
    -- hl.exec_cmd("hyprpm reload")
    -- hl.exec_cmd("hyprpm update")


    -- hl.exec_cmd("/usr/lib/polkit-1/polkit-agent-helper-1")
    -- Polkit authentication agent (shows password/fingerprint prompts, e.g. Bitwarden unlock)
    hl.exec_cmd("uwsm-app -- /usr/lib/polkit-kde-authentication-agent-1")
    -- hl.exec_cmd("uwsm-app -- elephant")
end)
