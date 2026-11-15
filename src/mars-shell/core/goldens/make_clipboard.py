#!/usr/bin/env python3

import json
import os
import random
import sys
import tempfile
import warnings
from pathlib import Path
from urllib.parse import quote

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

TREE = Path(tempfile.gettempdir()) / "mars-clip-golden"
HOME = TREE / "home"
os.environ["HOME"] = str(HOME)

from mars_shell.panels import clipboard as cb

cb.CACHE = Path("/CACHE/mars/clipthumbs")
R = random.Random(20261115)
OUT = []

FILES = ["Videos/rec 2026-11-14.mp4", "Pictures/shot.PNG", "Music/a song.flac", "Documents/paper.pdf",
         "Documents/notes.txt", "Downloads/archive.tar.gz", "Pictures/Folder", "weird/ünïcode é.webp", "x/.hidden",
         "x/noext", "x/a.JPEG", "x/b.svg", "x/c.mkv", "x/d.opus", "x/e.m4a"]


def make_tree():
    import shutil
    shutil.rmtree(TREE, ignore_errors=True)
    for rel in FILES:
        p = HOME / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        if rel.endswith("Folder"):
            p.mkdir(exist_ok=True)
        else:
            p.write_bytes(b"x")


def uri(rel, missing=False):
    p = HOME / rel if not missing else TREE / "gone" / rel
    return "file://" + quote(str(p))


TEXTS = ["hello world", "  padded  ", "", "Some Long Text " * 40, "café ☕ — dash", "#abc", "#AABBCC", " #11223344 ",
         "#abcd", "#12345", "rgb(1, 2, 3)", "rgba(10%, 20%, 30%, .5)", "rgb (1,2,3)", "RGB(1,2,3)", "hsl(1,2%,3%)",
         "rgba(1,2,3,0.5) trailing", "file://", "file:///tmp/x file:///tmp/y", "file:///tmp/x notafile",
         "https://example.com/a?b=c", "[[ binary data 34 KiB png 1200x800 ]]", "[[ binary data 1.2 MiB jpeg 4000x3000 ]]",
         "[[ binary data 10 B webp 1x1 ]]", "[[ binary data 34 KiB png 1200x800 ]] ", "[[ binary data png 1x1 ]]",
         "[[ binary data 3 KiB svg+xml 10x10 ]]", "[[ binary data 2 KiB x-icon 32x32 ]]", "tab\tinside", "ID", "😀😀",
         "line one\\nline two", " nbsp ", " em space"]


def line_for():
    roll = R.random()
    if roll < 0.35:
        n = R.choice([1, 1, 1, 2, 3])
        rels = R.sample(FILES, n)
        toks = [uri(r, missing=R.random() < 0.15) for r in rels]
        return " ".join(toks)
    return R.choice(TEXTS)


def ident():
    return R.choice([str(R.randint(1, 99999)), "0", "007", "x1", "", "-3", "١٢", "²"])


def describe(item):
    title = meta = None
    if item.kind == "color":
        title, glyph = item.preview, None
    else:
        glyph = cb.ICON_TEXT
        if item.kind == "image":
            glyph = cb.ICON_IMAGE
            i = item.image
            title = f"image · {i['fmt']} · {i['w']}×{i['h']} · {i['size']}"
        elif item.kind == "files":
            kind, glyph = item.kinds[0]
            title = item.files[0].name + (f"  +{len(item.files) - 1} more" if len(item.files) > 1 else "")
            meta = f"{kind} · {cb.tilde(item.files[0].parent)}"
        else:
            title = item.preview
    return {"id": item.id, "kind": item.kind, "preview": item.preview, "haystack": item.haystack, "mime": item.mime,
            "image": item.image, "files": [str(p) for p in item.files] if item.files else None,
            "kinds": [list(k) for k in item.kinds], "visual": cb.has_visual(item) if item.kind in ("image", "files") else False,
            "cache": str(cb.cache_path(item)), "title": title, "meta": meta, "glyph": glyph}


def main():
    make_tree()
    lines = []
    for t in TEXTS:
        lines.append(f"{R.randint(1, 999)}\t{t}")
    for _ in range(400):
        lines.append(f"{ident()}\t{line_for()}")
    lines += ["12345", "\tno id", "5\t", "6"]
    for line in lines:
        item = cb.classify(line)
        OUT.append({"case": "item", "line": line, "out": describe(item) if item else None})
    blob = "\n".join(lines[:60]) + "\r\n77\tcarriage\r\n78\tform\x0cfeed\n"
    OUT.append({"case": "load", "text": blob,
                "out": [describe(i)["id"] for i in (cb.classify(x) for x in blob.splitlines()) if i]})
    for q in ["", "image", "video png", "COLOR", "colour", "hello", "files", "folder", "x", "1200x800", "café", "zzz",
              "file pdf", "image jpeg", "  spaced   out  ", "audio", "mp4"]:
        query = q.lower().split()
        items = [i for i in (cb.classify(x) for x in lines) if i]
        OUT.append({"case": "search", "query": q,
                    "out": [i.id + "|" + i.preview[:20] for i in items if i.matches(query)]})
    with open(HERE / "clipboard.jsonl", "w") as f:
        f.write(json.dumps({"case": "env", "home": str(HOME), "tree": str(TREE), "files": FILES, "lines": lines},
                           ensure_ascii=False) + "\n")
        for c in OUT:
            f.write(json.dumps(c, ensure_ascii=False) + "\n")
    print(f"{len(OUT)} cases -> {HERE / 'clipboard.jsonl'}")
    import shutil
    shutil.rmtree(TREE, ignore_errors=True)


if __name__ == "__main__":
    main()
