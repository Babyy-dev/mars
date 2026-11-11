-- TinyHand pointer (Linux port, ~/dev/tinyhand/linux). Remove this file and its
-- source() line in bindings.lua to unbind.
hl.bind("CTRL + ALT + H", hl.dsp.exec_cmd("tinyhand toggle"), { description = "TinyHand pointer" })
hl.bind("CTRL + ALT + X", hl.dsp.exec_cmd("tinyhand clear"), { description = "TinyHand: clear drawing" })
hl.layer_rule({ match = { namespace = "tinyhand" }, no_anim = true })
-- Hold Left Alt to click for real (the key still reaches apps). Last, so an
-- unsupported option here can't stop the bindings above from loading.
hl.bind("Alt_L", hl.dsp.exec_cmd("tinyhand real on"), { non_consuming = true })
hl.bind("ALT + Alt_L", hl.dsp.exec_cmd("tinyhand real off"), { non_consuming = true, release = true })
