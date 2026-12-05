-- How input feels: [input] in ~/.config/mars/settings.toml (repeat_rate, repeat_delay,
-- sensitivity, natural_scroll_mouse, natural_scroll_touchpad, tap_to_click, scroll_speed), written
-- by Settings > Keyboard & Mouse. mars-core runs this file again (hyprctl eval dofile) after such a
-- change, so a choice applies at once. It never sets the keymap: that is input.lua's, and setting
-- it again would reset the active layout. Without a choice the pointer speed is libinput's.
local chosen = dofile(os.getenv("HOME") .. "/.config/hypr/mars-settings.lua")("input")

-- mars-core reads these back, so Settings shows a speed against the one this file starts from
mars_input_defaults = {
    sensitivity = 0,
    scroll_speed = 0.4,
}

local function number(value, default)
    return type(value) == "number" and value or default
end

local function flag(value, default)
    if type(value) == "boolean" then
        return value
    end
    return default
end

hl.config({
    input = {
        repeat_rate = number(chosen.repeat_rate, 40),
        repeat_delay = number(chosen.repeat_delay, 600),

        -- every pointer: Hyprland has no touchpad-only speed, and mars-core's swipe tracking
        -- reads this one. A mouse that needs its own goes in hl.device by name.
        sensitivity = number(chosen.sensitivity, mars_input_defaults.sensitivity),
        natural_scroll = flag(chosen.natural_scroll_mouse, false),

        touchpad = {
            scroll_factor = number(chosen.scroll_speed, mars_input_defaults.scroll_speed),
            natural_scroll = flag(chosen.natural_scroll_touchpad, true),
            tap_to_click = flag(chosen.tap_to_click, true),
            clickfinger_behavior = true,
        },
    },

    gestures = {
        workspace_swipe_distance = 400,
        workspace_swipe_cancel_ratio = 0.3,
    },
})

-- Touchpad gestures are in bindings/gestures.lua; the per-app scroll speeds in windows.lua.
