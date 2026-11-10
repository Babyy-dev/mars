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

hl.layer_rule({ match = { namespace = "swaync-control-center" }, blur = true })
-- hl.layer_rule({ match = { namespace = "swaync-notification-window" }, ignore_alpha = 0 })
hl.layer_rule({ match = { namespace = "swaync-control-center" }, animation = "slide left" })
-- hl.layer_rule({ match = { namespace = "swaync-control-center" }, ignore_alpha = 0 })


-- Remove 1px border around screenshots (slurp's selection layer)
hl.layer_rule({ match = { namespace = "selection" }, no_anim = true })
hl.layer_rule({ match = { namespace = "anyrun" }, animation = "fade" })  -- the blur fades with it (anyrun.css)
-- mars-emoji animates itself (a spring out of the caret, see Scaler): Hyprland's popin
-- only moves a layer, it never scales it.
hl.layer_rule({ match = { namespace = "mars-emoji" }, no_anim = true })
-- so does the volume/brightness pop-up (mars-osd); everything inside it moves on its own springs
hl.layer_rule({ match = { namespace = "mars-osd" }, animation = "popin 90%" })
hl.layer_rule({ match = { namespace = "mars-emoji-catcher" }, no_anim = true })
hl.layer_rule({ match = { namespace = "mars-lens" }, no_anim = true })
hl.layer_rule({ match = { namespace = "mars-overview" }, no_anim = true })
hl.layer_rule({ match = { namespace = "mars-media" }, no_anim = true })
hl.layer_rule({ match = { namespace = "mars-vpn" }, no_anim = true })
-- mars-shell's panels: Hyprland fades their layers in and out, which takes the
-- compositor's blur behind their glass with it (a GTK fade can't reach it); the cards
-- themselves spring in and out on their own (mars_shell/shared/motion.py, Presence)
for _, panel in ipairs({ "mars-session", "mars-power", "mars-clipboard", "mars-wifi" }) do
    hl.layer_rule({ match = { namespace = panel }, animation = "fade" })
end
-- anyrun / mars-clipboard blur comes from `backdrop-filter` in their CSS: GTK 4.24 controls
-- blur itself (ext-background-effect), so Hyprland blur layer rules have no effect on them.

-- Float LocalSend and fzf file picker
hl.window_rule({ match = { class = "(Share|localsend)" }, float = true, center = true })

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

hl.window_rule({ match = { class = "(blueberry.py|org.pulseaudio.pavucontrol)" }, tag = "+floating-window" })
hl.window_rule({
    match = {
        class = "(xdg-desktop-portal-gtk|org.gnome.Nautilus)",
        title = "^(Open.*Files?|Open [F|f]older.*|Save.*Files?|Save.*As|Save|All Files)",
    },
    tag = "+floating-window",
})

-- No transparency on media windows
hl.window_rule({ match = { class = "^(vlc|mpv|org.kde.kdenlive|com.obsproject.Studio|imv)$" }, opacity = "1 1" })
