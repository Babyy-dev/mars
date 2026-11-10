local dsp = hl.dsp

hl.bind("SUPER + W", dsp.window.close(), { description = "Close window" })
hl.bind("CTRL + ALT + DELETE", dsp.exec_cmd("mars-shell toggle session"), { description = "Power menu" })

hl.bind("SUPER + SLASH", dsp.layout("togglesplit"), { description = "Toggle split" }) -- dwindle
hl.bind("SUPER + P", dsp.window.pseudo(), { description = "Pseudo window" }) -- dwindle
hl.bind("SUPER + grave", dsp.window.float(), { description = "Toggle floating" })
hl.bind("SUPER + F11", dsp.window.fullscreen({ mode = "fullscreen" }), { description = "Force full screen" })
hl.bind("SUPER + ALT + F11", dsp.window.fullscreen({ mode = "maximized" }), { description = "Full width" })

local directions = {
    { arrow = "LEFT", vim = "H", dir = "left" },
    { arrow = "DOWN", vim = "J", dir = "down" },
    { arrow = "UP", vim = "K", dir = "up" },
    { arrow = "RIGHT", vim = "L", dir = "right" },
}

for _, d in ipairs(directions) do
    hl.bind("SUPER + " .. d.arrow, dsp.focus({ direction = d.dir }), { description = "Move focus " .. d.dir })
end
for _, d in ipairs(directions) do
    hl.bind("SUPER + " .. d.vim, dsp.focus({ direction = d.dir }), { description = "Move focus " .. d.dir })
end

-- code:10..19 are the 1..0 keys, by position (so they work on any layout)
for i = 1, 10 do
    local code = "code:" .. (i == 1 and 19 or i + 8)
    hl.bind("SUPER + " .. code, dsp.focus({ workspace = i }), { description = "Go to workspace " .. i })
    hl.bind("SUPER + SHIFT + " .. code, dsp.window.move({ workspace = i }),
        { description = "Move window to workspace " .. i })
end

hl.bind("SUPER + TAB", dsp.focus({ workspace = "e+1" }), { description = "Next workspace" })
hl.bind("SUPER + SHIFT + TAB", dsp.focus({ workspace = "e-1" }), { description = "Previous workspace" })
-- hl.bind("SUPER + CTRL + TAB", dsp.focus({ workspace = "previous" }), { description = "Former workspace" })

for _, d in ipairs(directions) do
    hl.bind("SUPER + SHIFT + " .. d.arrow, dsp.window.swap({ direction = d.dir }), { description = "Swap window " .. d.dir })
end
for _, d in ipairs(directions) do
    hl.bind("SUPER + SHIFT + " .. d.vim, dsp.window.swap({ direction = d.dir }), { description = "Swap window " .. d.dir })
end

-- Cycle like ms windwos, revealing the window on top
hl.bind("ALT + TAB", function()
    hl.dispatch(dsp.window.cycle_next())
    hl.dispatch(dsp.window.alter_zorder({ mode = "top" }))
end, { description = "Cycle to next window" })
hl.bind("ALT + SHIFT + TAB", function()
    hl.dispatch(dsp.window.cycle_next({ next = false }))
    hl.dispatch(dsp.window.alter_zorder({ mode = "top" }))
end, { description = "Cycle to prev window" })

-- Resize wdinows (code:20 is the - key, code:21 the = key)
local function resize(keys, desc, x, y)
    hl.bind(keys, dsp.window.resize({ x = x, y = y, relative = true }), { repeating = true, description = desc })
end
resize("SUPER + code:20", "Expand window left", -50, 0)
resize("SUPER + code:21", "Shrink window left", 50, 0)
resize("SUPER + SHIFT + code:20", "Shrink window up", 0, -50)
resize("SUPER + SHIFT + code:21", "Expand window down", 0, 50)
resize("SUPER + ALT + code:20", "Expand window left", -10, 0)
resize("SUPER + ALT + code:21", "Shrink window left", 10, 0)
resize("SUPER + ALT + SHIFT + code:20", "Shrink window up", 0, -10)
resize("SUPER + ALT + SHIFT + code:21", "Expand window down", 0, 10)

-- -- Scroll through existing workspaces with SUPER + scroll
-- hl.bind("SUPER + mouse_down", dsp.focus({ workspace = "e+1" }), { description = "Scroll active workspace forward" })
-- hl.bind("SUPER + mouse_up", dsp.focus({ workspace = "e-1" }), { description = "Scroll active workspace backward" })

hl.bind("SUPER + mouse:272", dsp.window.drag(), { mouse = true, description = "Move window" }) -- lmb
hl.bind("SUPER + mouse:273", dsp.window.resize(), { mouse = true, description = "Resize window" }) -- rmb

hl.bind("SUPER + ESCAPE", dsp.exec_cmd("mars-overview"), { description = "Workspace overview" })

-- grouping shit
hl.bind("SUPER + G", dsp.group.toggle(), { description = "Toggle window grouping" })
hl.bind("SUPER + ALT + G", dsp.window.move({ out_of_group = true }), { description = "Move active window out of group" })

for _, d in ipairs(directions) do
    hl.bind("SUPER + ALT + " .. d.arrow, dsp.window.move({ into_group = d.dir }),
        { description = "Move window to group on " .. d.dir })
end

hl.bind("SUPER + ALT + TAB", dsp.group.next(), { description = "Next window in group" })
hl.bind("SUPER + ALT + SHIFT + TAB", dsp.group.prev(), { description = "Previous window in group" })

for i = 1, 5 do
    hl.bind("SUPER + ALT + " .. i, dsp.group.active({ index = i }), { description = "Switch to group window " .. i })
end
