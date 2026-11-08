import os
import sys

# gtk4-layer-shell must load before libwayland-client, which from Python means
# LD_PRELOAD. The mars-overview launcher sets it; re-exec once if run directly.
LAYER_SHELL = "/usr/lib/libgtk4-layer-shell.so"
if "libgtk4-layer-shell" not in os.environ.get("LD_PRELOAD", ""):
    os.environ["LD_PRELOAD"] = f"{LAYER_SHELL} {os.environ.get('LD_PRELOAD', '')}".strip()
    os.execv(sys.executable, [sys.executable, "-m", "mars_overview", *sys.argv[1:]])

import gi  # noqa: E402

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Gsk", "4.0")
gi.require_version("Graphene", "1.0")
gi.require_version("Pango", "1.0")
gi.require_version("Gtk4LayerShell", "1.0")

from .app import main  # noqa: E402

sys.exit(main())
