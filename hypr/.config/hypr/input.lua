-- The keymap: [input] in ~/.config/mars/settings.toml (kb_layout, kb_variant, kb_model,
-- kb_options), written by Settings > Keyboard & Mouse. mars-core runs this file again (hyprctl
-- eval dofile) after a keymap change, so a choice applies at once; running it resets the active
-- layout, so it holds the keymap only. Without them the keyboard is the system's. Key repeat and
-- the pointer are input-feel.lua's.
local chosen = dofile(os.getenv("HOME") .. "/.config/hypr/mars-settings.lua")("input")

local function read_lines(path, each)
    local file = io.open(path)
    if file then
        for line in file:lines() do
            each(line)
        end
        file:close()
    end
end

-- The keymap the system was set up with (localectl writes it to vconsole.conf and the X11
-- file), so a new install types in its own layout. An install that wrote only a console
-- KEYMAP gets its row in kbd-model-map, exact names only, as localectl converts it here
-- (its other guess needs kbd's converted xkb keymaps, which this system doesn't ship).
local function system_keyboard()
    local found, keymap = {}, nil
    read_lines("/etc/vconsole.conf", function(line)
        local key, value = line:match('^%s*XKB(%u+)%s*=%s*"?(.-)"?%s*$')
        if key and value ~= "" then
            found[key:lower()] = value
        end
        keymap = line:match('^%s*KEYMAP%s*=%s*"?([^"%s]+)') or keymap
    end)
    if found.layout then
        return found
    end
    found = {}
    read_lines("/etc/X11/xorg.conf.d/00-keyboard.conf", function(line)
        local key, value = line:match('^%s*Option%s+"Xkb(%a+)"%s+"(.-)"')
        if key and value ~= "" then
            found[key:lower()] = value
        end
    end)
    if found.layout then
        return found
    end
    if not keymap then
        return found
    end
    read_lines("/usr/share/systemd/kbd-model-map", function(line)
        local console, layout, model, variant, options = line:match("^(%S+)%s+(%S+)%s+(%S+)%s+(%S+)%s+(%S+)")
        if console == keymap and not found.layout then
            local function given(value)
                return value ~= "-" and value or nil
            end
            -- options too: a two-layout row ("ru,us") switches with its grp: option
            found = { layout = layout, model = given(model), variant = given(variant), options = given(options) }
        end
    end)
    return found
end

-- terminate: is an X server's kill key, nothing here
local function without_terminate(options)
    local kept = {}
    for option in (options or ""):gmatch("[^,]+") do
        if not option:match("^terminate:") then
            kept[#kept + 1] = option
        end
    end
    return table.concat(kept, ",")
end

local function text(value)
    return type(value) == "string" and value or nil
end

-- a chosen layout brings its own variant and model: the system's may not fit it
local system = system_keyboard()
local keyboard = text(chosen.kb_layout) and {} or system

hl.config({
    input = {
        kb_layout = text(chosen.kb_layout) or keyboard.layout or "us",
        kb_variant = text(chosen.kb_variant) or keyboard.variant or "",
        kb_model = text(chosen.kb_model) or keyboard.model or "",
        kb_options = text(chosen.kb_options) or without_terminate(system.options),
        kb_rules = "",
    },
})
