#!/usr/bin/env python3

import json
import sys
import tempfile
import warnings
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "mars-legacy"))
warnings.simplefilter("ignore")

from mars_shell.panels import clipboard

NS = 'xmlns="http://www.w3.org/2000/svg"'
SHAPE = '<rect x="1" y="1" width="8" height="8" fill="#c33"/><circle cx="5" cy="5" r="3" fill="#36c"/>'
SIZES = [
    'width="400" height="100"', 'width="100" height="400"', 'width="50" height="30"', 'width="320" height="140"',
    'width="321" height="140"', 'width="1000" height="1000"', 'width="1" height="1"', 'width="3" height="900"',
    'width="900" height="3"', 'width="10cm" height="5cm"', 'width="72pt" height="36pt"', 'width="2in" height="1in"',
    'width="400px" height="300px"', 'viewBox="0 0 50 30"', 'viewBox="0 0 1600 900"', 'viewBox="0 0 24 24"',
    'width="500" viewBox="0 0 10 5"', 'height="500" viewBox="0 0 10 5"', 'width="333.7" height="99.9"',
    'width="12em" height="3em"',
]


def main():
    tmp = Path(tempfile.mkdtemp(prefix="mars-svg-goldens-"))
    cases = []
    texts = [f'<svg {NS} {size}>{SHAPE}</svg>' for size in SIZES]
    texts += ['<svg>not closed', '', f'<svg {NS} width="0" height="0">{SHAPE}</svg>', 'plain text, not an svg']
    for text in texts:
        try:
            pb = clipboard.pixbuf(text.encode())
            size = [pb.get_width(), pb.get_height()]
        except Exception:
            size = None
        cases.append({"svg": text, "size": size})
    target = HERE / "clipboard_svg.jsonl"
    with open(target, "w") as f:
        for c in cases:
            f.write(json.dumps(c, separators=(",", ":")) + "\n")
    for p in tmp.iterdir():
        p.unlink()
    tmp.rmdir()
    print(f"{len(cases)} cases -> {target}", file=sys.stderr)


if __name__ == "__main__":
    main()
