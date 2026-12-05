-- Hyprland 0.57+ reads only Lua (hypridle keeps its .conf).
-- Each part lives in its own file next to this one. source() runs a file the way
-- hyprlang's source= did: a broken file lands in the error bar, and the rest still loads.
-- It goes through require, not dofile: Hyprland reloads on save only the files it saw required.

local dir = os.getenv("HOME") .. "/.config/hypr/"
local errors = {}

function source(name)
    local ok, err = pcall(require, dir .. name)
    if not ok then
        errors[#errors + 1] = tostring(err)
    end
end

-- auto-HDR off
source("hdr")
-- per machine, not in git: Settings > Arrangement writes it, setup.sh starts new machines on a default
source("monitors")
source("input")
source("input-feel")
-- before the bindings: lets the launcher find a binding by what it does, and run it
source("shortcuts")
source("bindings")

source("envs")
source("looknfeel")

source("windows")

source("autostart")

-- experimental: windows dent where you click (src/hypr/plugins/mars-press)
source("mars-press")
-- tells the shell when a drag starts and ends, for the Devices shelf (src/hypr/plugins/mars-drag)
source("mars-drag")
-- the cursor glides to where focus changes move it (src/hypr/plugins/mars-glide)
source("mars-glide")
-- a glass card holds the spot where a launched app will open (src/hypr/plugins/mars-hyprskeleton)
source("mars-hyprskeleton")
-- the three-finger workspace swipe follows the fingers and settles with a spring (src/hypr/plugins/mars-swipe)
source("mars-swipe")
-- a resized window waits for its app's new layout, then moves with it as one image (src/hypr/plugins/mars-resize)
source("mars-resize")
-- shake the pointer and the cursor grows so you can find it (src/hypr/plugins/mars-shake)
source("mars-shake")
-- throw a floating window: it glides, and parks at the edge it is thrown at (src/hypr/plugins/mars-fling2snap)
source("mars-fling2snap")
-- pinch four or five fingers and the desktop shrinks into the overview (src/hypr/plugins/mars-pinch)
source("mars-pinch")
-- blurred backdrops drawn as lens glass for Settings > Windows > Glass (src/hypr/plugins/mars-glass)
source("mars-glass")
-- Settings > Windows (spacing, focus, the dent): last, so its choices win
source("window-choices")
-- hyprctl marscaret: where the text caret is, for mars-emoji (src/hypr/plugins/mars-caret)
source("mars-caret")

-------------------
--- PERMISSIONS ---
-------------------

-- See https://wiki.hypr.land/configuring/core/advanced-configuration/permissions/
-- Please note permission changes here require a Hyprland restart and are not applied on-the-fly
-- for security reasons

-- hl.config({ ecosystem = { enforce_permissions = true } })

-- hl.permission({ binary = "/usr/(bin|local/bin)/grim", type = "screencopy", mode = "allow" })
-- hl.permission({ binary = "/usr/(lib|libexec|lib64)/xdg-desktop-portal-hyprland", type = "screencopy", mode = "allow" })
-- hl.permission({ binary = "/usr/(bin|local/bin)/hyprpm", type = "plugin", mode = "allow" })


-- Per-device config, see https://wiki.hypr.land/configuring/core/devices/
hl.device({
    name = "lenovo-bluetooth-mouse",
    sensitivity = 1.0, -- the maximum (hyprlang took 1.5 and clamped it)
})

if #errors > 0 then
    error(table.concat(errors, "\n"), 0)
end
