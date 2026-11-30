-- The rig (../shared/rig) adds these when it loads mars-fling2snap: floating test windows (class th, and pip: pinned with no_anim, like a picture-in-picture) and a plain left drag that moves windows.
hl.window_rule({ name = "th", match = { class = "^th$" }, float = true, center = true, size = { 400, 300 } })
hl.bind("mouse:272", hl.dsp.window.drag(), { mouse = true })
hl.window_rule({ name = "pip", match = { class = "^pip$" }, float = true, pin = true, no_anim = true, size = { 400, 300 }, move = "1000 100" })
