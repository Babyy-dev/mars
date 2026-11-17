-- The launcher finds a key binding by what it does ("close window", "screenshot") and
-- can run it (mars-shell's launcher/shortcuts.py). `hyprctl binds` lists the keys and the
-- descriptions but can't run one, so hl.bind is wrapped to remember each binding's
-- action under its keys, and mars_run_binding("SUPER+SHIFT+code:10") runs it
-- (`hyprctl eval`). Sourced before the bindings.
--
-- Settings' Shortcuts page lists the bindings in groups. A bindings file names its group
-- with mars_bind_group("Windows") before its binds; `hyprctl binds` has no room for it and
-- `hyprctl eval` answers only "ok", so mars_write_binding_groups(path) writes
-- "KEYS<tab>GROUP<tab>DEMO" lines (KEYS named as below) to a file mars-core reads. A bind's
-- `demo` option names the scene the page plays for it; it is taken out before hl.bind sees it.
-- Gestures are listed too: hl.gesture is wrapped the same way (`description` and `demo` taken
-- out), and mars_gesture_note({...}) lists one mars-core follows itself. Their lines are
-- "MODS+gesture:FINGERS:DIRECTION<tab>GROUP<tab>DEMO<tab>DESCRIPTION".

local bind = mars_bind_unwrapped or hl.bind -- (wrap once: a reload may keep the Lua state)
mars_bind_unwrapped = bind
local gesture = mars_gesture_unwrapped or hl.gesture
mars_gesture_unwrapped = gesture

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
local groups = {}
local group = "Other"

function mars_bind_group(title)
    group = title
end

-- opts without the fields only this file reads
local function passed(opts, ...)
    local out = {}
    for k, v in pairs(opts) do out[k] = v end
    for _, field in ipairs({ ... }) do out[field] = nil end
    return out
end

hl.bind = function(keys, action, opts, ...)
    local described = type(opts) == "table" and opts.description ~= nil
    if type(keys) == "string" and described and not opts.release then
        groups[#groups + 1] = name(keys) .. "\t" .. group .. "\t" .. (opts.demo or "")
    end
    if type(keys) == "string" and not (type(opts) == "table" and (opts.release or opts.mouse)) then
        actions[name(keys)] = action
    end
    if type(opts) == "table" and opts.demo ~= nil then
        opts = passed(opts, "demo")
    end
    return bind(keys, action, opts, ...)
end

function mars_gesture_note(opts)
    if opts.description == nil then return end
    local keys = (opts.mods and opts.mods .. " + " or "") .. "gesture:" .. opts.fingers .. ":" .. opts.direction
    groups[#groups + 1] = name(keys) .. "\t" .. group .. "\t" .. (opts.demo or "") .. "\t" .. opts.description
end

hl.gesture = function(opts, ...)
    if type(opts) ~= "table" then return gesture(opts, ...) end
    mars_gesture_note(opts)
    return gesture(passed(opts, "description", "demo"), ...)
end

function mars_write_binding_groups(path)
    local file = assert(io.open(path, "w"))
    file:write(table.concat(groups, "\n"), "\n")
    file:close()
end

function mars_run_binding(keys)
    local action = actions[name(keys)]
    if type(action) == "function" then
        action()
    elseif action ~= nil then
        hl.dispatch(action)
    end
end
