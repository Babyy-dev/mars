import os
import sys

# gtk4-layer-shell must load before libwayland-client, which from Python means
# LD_PRELOAD. The mars-lens launcher sets it; re-exec once if run directly.
LAYER_SHELL = "/usr/lib/libgtk4-layer-shell.so"
if "libgtk4-layer-shell" not in os.environ.get("LD_PRELOAD", ""):
    os.environ["LD_PRELOAD"] = f"{LAYER_SHELL} {os.environ.get('LD_PRELOAD', '')}".strip()
    os.execv(sys.executable, [sys.executable, "-m", "mars_lens", *sys.argv[1:]])

# The look and motion are mars-shell's design system (projects/mars-shell/mars_shell/shared).
# Lens stays its own process (a rare, heavy screen capture); it only imports those modules.
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__)))),
                                "mars-shell"))

import gi  # noqa: E402

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Gsk", "4.0")
gi.require_version("Graphene", "1.0")
gi.require_version("Pango", "1.0")
gi.require_version("Gtk4LayerShell", "1.0")

from .app import main  # noqa: E402

sys.exit(main())
