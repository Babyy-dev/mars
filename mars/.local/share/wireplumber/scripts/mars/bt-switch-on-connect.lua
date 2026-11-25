-- Make a Bluetooth output the default sink as soon as it connects
-- (what PulseAudio's module-switch-on-connect did). When it disconnects,
-- WirePlumber falls back to the previous default on its own.
--
-- The object managers are globals on purpose: chunk-level locals get
-- garbage-collected once the script finishes loading, and the hook dies.

bt_switch_metadata_om = ObjectManager {
  Interest {
    type = "metadata",
    Constraint { "metadata.name", "=", "default" },
  }
}

-- device.api isn't a global property on nodes, so match on node.name.
bt_switch_sinks_om = ObjectManager {
  Interest {
    type = "node",
    Constraint { "media.class", "=", "Audio/Sink" },
    Constraint { "node.name", "#", "bluez_output.*" },
  }
}

bt_switch_sinks_om:connect ("object-added", function (_, node)
  local metadata = bt_switch_metadata_om:lookup ()
  local name = node.properties ["node.name"]
  if metadata and name then
    metadata:set (0, "default.configured.audio.sink", "Spa:String:JSON",
        Json.Object { name = name }:to_string ())
  end
end)

bt_switch_metadata_om:activate ()
bt_switch_sinks_om:activate ()
