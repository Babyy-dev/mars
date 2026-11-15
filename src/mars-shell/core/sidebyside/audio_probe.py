#!/usr/bin/env python3
"""Reference probe for audio (INTERFACE.md 7.3): what today's Python shows, strictly
reading PipeWire.

    python3 -I sidebyside/audio_probe.py [EVERY_S]

Today's shared/audio.py client (WirePlumber's library, its default-nodes-api and
mixer-api, cubic scale) watched in a GLib loop, drawn by the goldens' stand-ins for the
Sound panel and the bar (make_audio.py's view_of: the real Section.draw, draw_apps and
refresh_sound). It never sets anything. One JSON line per burst of changes and every
EVERY_S seconds. PIPEWIRE_REMOTE / PIPEWIRE_RUNTIME_DIR choose the PipeWire, as for any
client.
"""

import json
import sys
import time
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "goldens"))
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from mars_shell.shared import audio as audiomod, audio_endpoints as ep

real_routes = ep.routes
import make_audio as mk

ep.routes = real_routes
audiomod.Wp = None

from gi.repository import GLib

every = float(sys.argv[1]) if len(sys.argv) > 1 else 5.0
a = audiomod.Audio()
sections, panel = mk.panel_stand_ins()


def emit():
    out = mk.view_of(a, sections, panel)
    out["ready"], out["connecting"], out["t"] = a.ready, a.connecting, time.time()
    print(json.dumps(out, ensure_ascii=False), flush=True)


def tick():
    if not a.ready and not a.connecting:
        a.start()
    emit()
    return True


a.watch(emit)
a.start()
GLib.timeout_add(int(every * 1000), tick)
GLib.MainLoop().run()
