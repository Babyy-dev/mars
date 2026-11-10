"""The bar's battery module: waybar's own trusts the firmware's "Charging" while it's
actually draining down to the limit.
"""

import json
import select

from .system import (
    CRITICAL_AT, GLYPHS, GLYPHS_CHARGING, GLYPH_PLUGGED, MODES, PROFILE, SAVER_AT,
    battery_info, on_ac, power_event, read, uevents)


def waybar() -> int:
    """Replaces waybar's battery module, which trusts the firmware's "Charging"
    while it's actually draining down to the limit."""
    udev = uevents()
    poller = select.poll()
    poller.register(udev, select.POLLIN)
    last = None
    while True:
        info = battery_info()
        if info:
            ac, cap = on_ac(), info["capacity"]
            level = min(cap // 10, 9)
            glyph = GLYPHS_CHARGING[level] if info["charging"] else GLYPH_PLUGGED if ac else GLYPHS[level]
            classes = ["charging" if info["charging"] else "plugged" if ac else "discharging"]
            if not ac and cap <= SAVER_AT:
                classes.append("critical" if cap <= CRITICAL_AT else "warning")
            mode = MODES.get(read(PROFILE), ("",))[0]
            out = json.dumps({"text": f"{glyph} {cap}%", "percentage": cap, "class": classes,
                              "tooltip": f"{info['detail']}\n{mode} mode" if mode else info["detail"]},
                             ensure_ascii=False)
            if out != last:
                try:
                    print(out, flush=True)
                except BrokenPipeError:
                    return 0
                last = out
        for _ in poller.poll(5_000):  # an event, or 5 s: re-read (it prints only changes)
            power_event(udev)
