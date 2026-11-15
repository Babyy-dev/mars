#!/usr/bin/env python3
import importlib
import sys
import unicodedata
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
SYMBOL_RANGES = importlib.import_module("mars_shell.panels.launcher.extras").SYMBOL_RANGES

out = HERE.parent / "daemon/src/modules/launcher/symbols.tsv"
rows = [f"{chr(c)}\t{name.lower().replace('-', ' ')}" for lo, hi in SYMBOL_RANGES
        for c in range(lo, hi + 1) if (name := unicodedata.name(chr(c), ""))]
out.write_text("\n".join(rows) + "\n")
print(f"{len(rows)} symbols (Unicode {unicodedata.unidata_version}) -> {out}", file=sys.stderr)
