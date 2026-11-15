#!/usr/bin/env python3
import sys
import unicodedata
from pathlib import Path

OUT = Path(__file__).resolve().parents[1] / "daemon/src/modules/media/unicode.tsv"


def main():
    lines = [f"# Python {sys.version.split()[0]}, Unicode {unicodedata.unidata_version}"]
    start = None
    for cp in range(0x110000 + 1):
        on = cp < 0x110000 and chr(cp).isalnum()
        if on and start is None:
            start = cp
        elif not on and start is not None:
            lines.append(f"A\t{start:x}\t{cp - 1:x}")
            start = None
    for cp in range(0x110000):
        if 0xD800 <= cp <= 0xDFFF:
            continue
        c = chr(cp)
        f = c.casefold()
        if f != c:
            lines.append(f"F\t{cp:x}\t{' '.join(f'{ord(x):x}' for x in f)}")
        if 0xAC00 <= cp <= 0xD7A3:
            continue
        d = unicodedata.normalize("NFKD", c)
        if d != c:
            lines.append(f"D\t{cp:x}\t{' '.join(f'{ord(x):x}' for x in d)}")
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(lines)} lines -> {OUT}")


if __name__ == "__main__":
    main()
