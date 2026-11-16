"""Whether an output plays into the room, where the microphone hears it, from the
PipeWire properties of its node, its device and the device's active route. The sound
panel in mars-shell names outputs the same way (its core's audio module), so the two
agree on which ones are speakers: the laptop's speaker and HDMI are out loud, its headphone
jack isn't, and a Bluetooth device goes by the kind it says it is.
"""

SINK, STREAM = "Audio/Sink", "Stream/Output/Audio"


def route_for(props, device_routes):
    index = props.get("card.profile.device")
    if index is None:
        return None
    try:
        index = int(index)
    except ValueError:
        return None
    return next((r for r in device_routes if r.get("device") == index), None)


def _port_type(route):
    info = (route or {}).get("info") or []
    pairs = info[1:]
    return {pairs[i]: pairs[i + 1] for i in range(0, len(pairs) - 1, 2)
            if isinstance(pairs[i], str)}.get("port.type", "")


def is_out_loud(props, device_props, route):
    """Anything but headphones and headsets, including a Bluetooth device that doesn't say
    what it is: lowering other sound costs little."""
    hint = " ".join((_port_type(route), props.get("device.icon_name", ""),
                     device_props.get("device.icon-name", ""),
                     device_props.get("device.form-factor", ""))).lower()
    if "headset" in hint or "handsfree" in hint or "headphone" in hint:
        return False
    return True
