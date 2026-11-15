#!/usr/bin/env python3
"""Reference probe for power (INTERFACE.md 7.3): what today's Python shows, read-only.

    python3 -I sidebyside/power_probe.py [EVERY_S]

Imports the GTK-free feeds (panels/power/system.py, the bar's battery source) and runs the
battery panel's own gather() + show_data() on a stand-in `self` (the goldens' one), plus
the bar's Battery.read_now on the same battery_info, every EVERY_S seconds (default 5).
Prints one JSON object a line, in the same terms compare_power.py takes from the core.
It reads sysfs and ~/.local/state/mars; it writes nothing (the stand-in's widgets are
plain objects; the panel's handlers that write are never called).

Like the bar, it keeps one Eta (the time-left average) for its whole run, so its estimate
and the core's start at the same moment but average separate readings.
"""

import json
import sys
import time
import warnings
from pathlib import Path
from types import SimpleNamespace

SHELL = Path(__file__).resolve().parents[3] / "mars-legacy"
sys.path.insert(0, str(SHELL))
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "goldens"))
warnings.simplefilter("ignore")

from mars_shell.panels.power import system
from mars_shell.panels.power import panel as power_panel
from mars_shell.panels.bar import sources

W = None


def stand_in():
    global W
    import importlib.util
    spec = importlib.util.spec_from_file_location("stand", Path(__file__).resolve().parents[1] / "goldens" / "make_power.py")
    src = spec.loader.get_source("stand")
    start, end = src.index("class W:"), src.index("\nR = random.Random(")
    ns = {"SimpleNamespace": SimpleNamespace, "power_panel": power_panel, "json": json}
    exec(src[start:end], ns)
    W = ns["W"]
    return ns["stand_in"](), ns["panel_view"]


def sample(s, panel_view):
    has_modes = bool(system.profile_choices())
    has_limit = bool(system.limit_path())
    if has_modes and not hasattr(s, "mode_buttons"):
        s.mode_buttons = {p: W() for p in system.profile_choices()}
    switches = {n: W() for n in system.TOGGLES if (system.FIRMWARE / n / "current_value").exists()}
    s.switches = switches
    s.revealer.reveal = bool(system.load_state().get("details_open"))
    got = {}
    power_panel.GLib = SimpleNamespace(idle_add=lambda fn, d: got.update(d=d), SOURCE_REMOVE=False)
    power_panel.PowerPanel.gather(s, s.revealer.reveal, s.history_at)
    d = got["d"]
    s.show_data(d)
    info = d["info"]
    sources.battery_info = lambda: info
    bar = sources.Battery.read_now()
    return {"t": time.time(), "info": info, "bar": list(bar) if bar else None,
            "panel": panel_view(s, has_modes, has_limit, switches), "profile": d["profile"]}


def main():
    every = float(sys.argv[1]) if len(sys.argv) > 1 else 5.0
    s, panel_view = stand_in()
    while True:
        print(json.dumps(sample(s, panel_view), ensure_ascii=False), flush=True)
        time.sleep(every)


if __name__ == "__main__":
    main()
