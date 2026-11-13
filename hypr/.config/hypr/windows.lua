-- See https://wiki.hypr.land/configuring/core/rules/window-rules/ for more
hl.window_rule({ match = { class = ".*" }, suppress_event = "maximize" })

-- Just dash of opacity by default
hl.window_rule({ match = { class = ".*" }, opacity = "0.95 0.87" })

-- Fix some dragging issues with XWayland
hl.window_rule({
    match = { class = "^$", title = "^$", float = true, xwayland = true, fullscreen = false, pin = false },
    no_focus = true,
})

-- App-specific tweaks
-- lookupfor existing ones

hl.window_rule({ match = { class = "zen" }, opacity = "1 0.92" })

-- video sites no opacty
-- hl.window_rule({ match = { initial_title = "((?i)(?:[a-z0-9-]+\\.)*youtube\\.com_/|app\\.zoom\\.us_/wc/home)" }, opacity = "1.0 1.0" })



-- Remove 1px border around screenshots (slurp's selection layer)
hl.layer_rule({ match = { namespace = "selection" }, no_anim = true })
-- A top layer that maps while something is fullscreen stays behind it, like the ones that
-- were there before (on by default, the bar showed over a fullscreen app whenever setup.sh
-- restarted mars-shell). The bar is the only top layer.
hl.config({ layers = { allow_new_top_layers_over_existing_fullscreen = false } })

-- The emoji picker's click-outside catcher is an overlay, so it still works over something
-- fullscreen; order 1 keeps it under the picker's card (higher sits lower).
hl.layer_rule({ match = { namespace = "mars-emoji-catcher" }, no_anim = true, order = 1 })
hl.layer_rule({ match = { namespace = "mars-lens" }, no_anim = true })
hl.layer_rule({ match = { namespace = "mars-overview" }, no_anim = true })
-- mars-shell's layers (its panels, the toasts, the lightbox, the frost under a sheet):
-- Hyprland fades each in and out whole, which takes the compositor's blur behind their
-- glass with it (a GTK fade can't reach it); the cards themselves spring in and out on
-- their own (mars_shell/shared/motion.py, Presence). Their blur comes from `backdrop-filter`
-- in their CSS: GTK 4.24 asks for it itself (ext-background-effect), so Hyprland's blur
-- layer rules have no effect on them (mars_shell/shared/theme.py, .glass).
for _, layer in ipairs({ "mars-session", "mars-power", "mars-clipboard", "mars-emoji", "mars-wifi",
    "mars-bluetooth", "mars-sound", "mars-vpn", "mars-osd", "mars-dictate", "mars-media", "mars-notifications",
    "mars-toasts", "mars-claude-popup", "mars-polkit", "mars-setup", "mars-launcher", "mars-lightbox", "mars-calendar",
    "mars-frost", "mars-inbox", "mars-inbox-call" }) do
    hl.layer_rule({ match = { namespace = layer }, animation = "fade" })
end

-- Float LocalSend and fzf file picker
hl.window_rule({ match = { class = "(Share|localsend)" }, float = true, center = true })

-- mars-shell's normal windows (shared/window.py app_window): the class is the host's, the
-- title says which. Settings-sized, floating.
hl.window_rule({ match = { class = "^dev\\.marsian\\.shell$", title = "^Dictation$" }, float = true, center = true, size = { 600, 720 } })
-- The Inbox (panels/inbox/window.py): chats at the left, a conversation at the right.
hl.window_rule({ match = { class = "^dev\\.marsian\\.shell$", title = "^Inbox$" }, float = true, center = true, size = { 1100, 760 } })

-- Picture-in-picture overlays
hl.window_rule({ match = { title = "(Picture.?in.?[Pp]icture)" }, tag = "+pip" })
hl.window_rule({
    match = { tag = "pip" },
    float = true,
    pin = true,
    size = { 600, 320 },
    keep_aspect_ratio = true,
    no_anim = true,
    opacity = "1 1",
    move = { "monitor_w-window_w-40", "monitor_h*0.04" },
})

-- Ferdium Steam
hl.window_rule({ match = { class = "ferdium" }, float = true, center = true, size = { 1500, 1000 }, opacity = "1 1" })

-- Float Steam
hl.window_rule({ match = { class = "steam" }, float = true, opacity = "1 1", idle_inhibit = "fullscreen" })
hl.window_rule({ match = { class = "steam", title = "Steam" }, center = true, size = { 1100, 700 } })
hl.window_rule({ match = { class = "steam", title = "Friends List" }, size = { 460, 800 } })

-- Floating windows
-- hl.window_rule({ match = { float = true }, animation = "slide" })
hl.window_rule({ match = { tag = "floating-window" }, float = true, center = true, size = { 800, 600 } })

hl.window_rule({ match = { class = "org.pulseaudio.pavucontrol" }, tag = "+floating-window" })
hl.window_rule({
    match = {
        class = "(xdg-desktop-portal-gtk|org.gnome.Nautilus)",
        title = "^(Open.*Files?|Open [F|f]older.*|Save.*Files?|Save.*As|Save|All Files)",
    },
    tag = "+floating-window",
})

-- No transparency on media windows
hl.window_rule({ match = { class = "^(vlc|mpv|org.kde.kdenlive|com.obsproject.Studio|imv)$" }, opacity = "1 1" })
