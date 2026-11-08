import importlib
import os
import sys
import types

# Two things only a fresh process can have, so re-exec once without them (respawns start
# with both). gtk4-layer-shell must load before libwayland-client, which from Python means
# LD_PRELOAD (the launcher sets it). And no `site` (python -S): it costs ~0.7MB for as long as
# the app waits in the background; the paths it adds are passed on in PYTHONPATH instead.
LAYER_SHELL = "/usr/lib/libgtk4-layer-shell.so"
if "libgtk4-layer-shell" not in os.environ.get("LD_PRELOAD", "") or not sys.flags.no_site:
    os.environ["LD_PRELOAD"] = f"{LAYER_SHELL} {os.environ.get('LD_PRELOAD', '')}".strip()
    if not sys.flags.no_site:
        import site
        paths = os.environ.get("PYTHONPATH", "").split(os.pathsep)
        paths += [p for p in (*site.getsitepackages(), site.getusersitepackages())
                  if os.path.isdir(p) and p not in paths]
        os.environ["PYTHONPATH"] = os.pathsep.join(filter(None, paths))
    os.execv(sys.executable, [sys.executable, "-S", "-m", "mars_overview", *sys.argv[1:]])


class Asyncio(types.ModuleType):
    """asyncio, as PyGObject sees it while it loads. gi imports asyncio up front, for awaiting
    GIO calls, which this app never does; with everything it pulls in (ssl, logging,
    inspect...) that's ~6MB the app would carry while it waits in the background. Loading,
    gi reads two names, stubbed here; any other name, asked by anyone, loads the real one."""

    InvalidStateError = type("InvalidStateError", (Exception,), {})

    @staticmethod
    def _get_running_loop():
        return None  # no asyncio loop runs here

    def __getattr__(self, name):
        if sys.modules.get("asyncio") is self:
            del sys.modules["asyncio"]
        return getattr(importlib.import_module("asyncio"), name)


sys.modules.setdefault("asyncio", Asyncio("asyncio"))

import gi  # noqa: E402

gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
gi.require_version("Gsk", "4.0")
gi.require_version("Graphene", "1.0")
gi.require_version("Pango", "1.0")
gi.require_version("Gtk4LayerShell", "1.0")

from .app import main  # noqa: E402

sys.exit(main())
