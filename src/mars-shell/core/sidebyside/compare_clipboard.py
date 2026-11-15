#!/usr/bin/env python3

import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
BIN = Path(os.environ.get("MARS_CORE_BIN") or Path.home() / ".cache/mars/core-target/release")

from mars_shell.panels import clipboard as cb


def ctl(d, *args):
    out = subprocess.run([str(BIN / "mars-core-ctl"), "--dir", str(d), *args], capture_output=True, text=True, timeout=5)
    if out.returncode != 0:
        raise RuntimeError(out.stderr.strip())
    return json.loads(out.stdout)


def python_rows():
    out = []
    for item in cb.load_items():
        if item.kind == "color":
            glyph, title, meta = None, item.preview, None
        elif item.kind == "image":
            i = item.image
            glyph, title, meta = cb.ICON_IMAGE, f"image · {i['fmt']} · {i['w']}×{i['h']} · {i['size']}", None
        elif item.kind == "files":
            kind, glyph = item.kinds[0]
            title = item.files[0].name + (f"  +{len(item.files) - 1} more" if len(item.files) > 1 else "")
            meta = f"{kind} · {cb.tilde(item.files[0].parent)}"
        else:
            glyph, title, meta = cb.ICON_TEXT, item.preview, None
        out.append({"id": item.id, "kind": item.kind, "preview": item.preview, "haystack": item.haystack,
                    "glyph": glyph, "title": title, "meta": meta, "mime": item.mime,
                    "visual": cb.has_visual(item), "cache": cb.cache_path(item).name})
    return out


def main():
    d = Path(tempfile.mkdtemp(prefix="mars-clip-cmp-"))
    log = open(d / "core.log", "w")
    core = subprocess.Popen([str(BIN / "mars-core"), "--profile", "test", "--dir", str(d), "--modules", "clipboard", "--observe"],
                            stdin=subprocess.DEVNULL, stdout=log, stderr=log)
    try:
        for _ in range(100):
            if (d / "core.sock").exists():
                break
            time.sleep(0.05)
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.connect(str(d / "core.sock"))
        s.sendall(b'{"t":"hello","proto":1,"role":"ui"}\n{"t":"cmd","id":"1","do":"ui.shown","args":{"surfaces":["clipboard"]}}\n')
        for _ in range(200):
            if ctl(d, "snap", "clipboard").get("state") in ("ready", "error"):
                break
            time.sleep(0.05)
        state = ctl(d, "snap", "clipboard")
        core_rows = ctl(d, "snap", "clipboard.items")
        py_rows = python_rows()
        print(f"core: {state['state']}, {len(core_rows)} items; python: {len(py_rows)} items")
        bad = 0
        if [r["id"] for r in core_rows] != [r["id"] for r in py_rows]:
            print("the items' ids or order differ")
            bad += 1
        cache = {r["id"]: r for r in core_rows}
        for p in py_rows:
            c = cache.get(p["id"])
            if c is None:
                continue
            c = dict(c, cache=(Path(c["thumb"]).name if c.get("thumb") else None))
            for k in ("kind", "preview", "haystack", "glyph", "title", "meta", "mime", "visual"):
                if c.get(k) != p[k]:
                    bad += 1
                    print(f"item {p['id']}: {k} differs (python {'set' if p[k] else 'empty'}, core {'set' if c.get(k) else 'empty'})")
        names = {r["id"]: cb.cache_path(i).name for r, i in zip(py_rows, cb.load_items())}
        for c in core_rows:
            if c.get("thumb") and Path(c["thumb"]).name != names.get(c["id"]):
                bad += 1
                print(f"item {c['id']}: thumbnail name differs")
        print(f"{bad} differences")
        s.close()
        return bad
    finally:
        core.terminate()
        core.wait(timeout=5)
        shutil.rmtree(d, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(1 if main() else 0)
