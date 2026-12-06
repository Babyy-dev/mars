import importlib
import importlib.machinery
import importlib.util
import os
import sys
from pathlib import Path

sys.dont_write_bytecode = True

REPO = Path(__file__).resolve().parents[2]
HELPERS = Path(os.environ.get("MARS_HELPERS_DIR") or REPO / "root/etc/mars")


def load(name: str):
    module_name = "mars_helper_" + name.replace("-", "_")
    loader = importlib.machinery.SourceFileLoader(module_name, str(HELPERS / name))
    spec = importlib.util.spec_from_loader(module_name, loader)
    module = importlib.util.module_from_spec(spec)
    loader.exec_module(module)
    return module


def shared():
    """mars_socket.py, the module the socket helpers share and import from their own folder."""
    if str(HELPERS) not in sys.path:
        sys.path.append(str(HELPERS))
    return importlib.import_module("mars_socket")
