#!/usr/bin/env python3
"""Writes few-emoji.ttf beside this file: a font with empty glyphs for a known few emoji.

Needs fontTools. Run by hand when the set below changes; the font is committed.
"""

from pathlib import Path

from fontTools.feaLib.builder import addOpenTypeFeaturesFromString
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen

UNITS_PER_EM = 1000
TONES = [0x1F3FB, 0x1F3FC, 0x1F3FD, 0x1F3FE, 0x1F3FF]

SINGLE = {
    "grin": 0x1F600,
    "wave": 0x1F44B,
    "thumb": 0x1F44D,
    "bird": 0x1F426,
    "fire": 0x1F525,
    "dog": 0x1F415,
    "vest": 0x1F9BA,
    "heart": 0x2764,
    "blackFlag": 0x1F3F4,
    "whiteFlag": 0x1F3F3,
    "rainbow": 0x1F308,
    "one": 0x31,
    "keycapMark": 0x20E3,
    "joiner": 0x200D,
    "letterF": 0x1F1EB,
    "letterJ": 0x1F1EF,
    "letterP": 0x1F1F5,
    "letterR": 0x1F1F7,
    **{f"tone{number}": tone for number, tone in enumerate(TONES, start=1)},
}

JOINED = {
    "serviceDog": ["dog", "joiner", "vest"],
    "flagJapan": ["letterJ", "letterP"],
    "rainbowFlag": ["whiteFlag", "joiner", "rainbow"],
    "keycapOne": ["one", "keycapMark"],
    **{f"thumbTone{number}": ["thumb", f"tone{number}"] for number in range(1, 6)},
    **{f"waveTone{number}": ["wave", f"tone{number}"] for number in range(1, 5)},
}


def main():
    glyphs = [".notdef", *SINGLE, *JOINED]
    font = FontBuilder(UNITS_PER_EM, isTTF=True)
    font.setupGlyphOrder(glyphs)
    font.setupCharacterMap({point: name for name, point in SINGLE.items()})
    empty = TTGlyphPen(None).glyph()
    font.setupGlyf(dict.fromkeys(glyphs, empty))
    font.setupHorizontalMetrics(dict.fromkeys(glyphs, (UNITS_PER_EM, 0)))
    font.setupHorizontalHeader(ascent=800, descent=-200)
    font.setupNameTable({"familyName": "Few Emoji", "styleName": "Regular"})
    font.setupOS2()
    font.setupPost()
    substitutions = "\n".join(
        f"    sub {' '.join(parts)} by {whole};" for whole, parts in JOINED.items()
    )
    addOpenTypeFeaturesFromString(
        font.font, f"feature ccmp {{\n{substitutions}\n}} ccmp;\n"
    )
    font.save(Path(__file__).with_name("few-emoji.ttf"))


if __name__ == "__main__":
    main()
