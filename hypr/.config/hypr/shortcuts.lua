-- The launcher finds a key binding by what it does ("close window", "screenshot") and
-- can run it (mars-shell's launcher/shortcuts.py). `hyprctl binds` lists the keys and the
-- descriptions but can't run one, so hl.bind is wrapped to remember each binding's
-- action under its keys, and mars_run_binding("SUPER+SHIFT+code:10") runs it
-- (`hyprctl eval`). Sourced before the bindings.

local bind = mars_bind_unwrapped or hl.bind -- (wrap once: a reload may keep the Lua state)
mars_bind_unwrapped = bind

local MODS = { SUPER = "SUPER", WIN = "SUPER", LOGO = "SUPER", MOD4 = "SUPER",
    CTRL = "CTRL", CONTROL = "CTRL", ALT = "ALT", MOD1 = "ALT", SHIFT = "SHIFT" }
local ORDER = { "SUPER", "CTRL", "ALT", "SHIFT" }

-- "CTRL + SUPER + PRINT" -> "SUPER+CTRL+print": modifiers in one order, the key lowercase
-- (the launcher names them the same way from `hyprctl binds`)
local function name(keys)
    local held, key = {}, ""
    for part in keys:gmatch("[^+]+") do
        local word = part:match("^%s*(.-)%s*$")
        local mod = MODS[word:upper()]
        if mod then held[mod] = true else key = word:lower() end
    end
    local out = {}
    for _, mod in ipairs(ORDER) do
        if held[mod] then out[#out + 1] = mod end
    end
    out[#out + 1] = key
    return table.concat(out, "+")
end

local actions = {}

hl.bind = function(keys, action, opts, ...)
    if type(keys) == "string" and not (type(opts) == "table" and (opts.release or opts.mouse)) then
        actions[name(keys)] = action
    end
    return bind(keys, action, opts, ...)
end

function mars_run_binding(keys)
    local action = actions[name(keys)]
    if type(action) == "function" then
        action()
    elseif action ~= nil then
        hl.dispatch(action)
    end
end
