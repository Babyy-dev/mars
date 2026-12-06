#!/usr/bin/env python3
import sys
import xml.etree.ElementTree as ElementTree
from pathlib import Path

from fontTools.colorLib.builder import buildCOLR, buildCPAL
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.svgLib.path import parse_path
from fontTools.ttLib.tables import otTables

HERE = Path(__file__).resolve().parent
BRAND = HERE.parents[3] / "mars" / ".local" / "share" / "mars" / "brand"
OUTPUT = HERE / "MarsIcons.ttf"
FAMILY = "Mars Icons"

UNITS_PER_EM = 1024
SVG_VIEWBOX = 256
SCALE = UNITS_PER_EM / SVG_VIEWBOX
CURVE_ERROR_UNITS = 1.0
FOREGROUND = 0xFFFF
SVG = "{http://www.w3.org/2000/svg}"

ICONS = {
    "mark": (0x100000, "mars-mark-mono.svg"),
    "mark-solid": (0x100001, "mars-mark-solid.svg"),
}


def layers_of(svg_file):
    root = ElementTree.parse(svg_file).getroot()
    if root.get("viewBox") != f"0 0 {SVG_VIEWBOX} {SVG_VIEWBOX}":
        sys.exit(f"{svg_file.name}: viewBox must be 0 0 {SVG_VIEWBOX} {SVG_VIEWBOX}")
    layers = []
    for parent in root.iter():
        for path in parent.findall(f"{SVG}path"):
            fill = path.get("fill") or parent.get("fill")
            if fill != "currentColor":
                sys.exit(f"{svg_file.name}: every path must fill with currentColor, found {fill}")
            layers.append((path.get("d"), float(path.get("opacity", "1"))))
    return layers


def outline(path_data):
    glyph_pen = TTGlyphPen(None)
    flip = (SCALE, 0, 0, -SCALE, 0, UNITS_PER_EM)
    for d in path_data:
        parse_path(d, TransformPen(Cu2QuPen(glyph_pen, CURVE_ERROR_UNITS, reverse_direction=True), flip))
    return glyph_pen.glyph()


def colour_layers(layer_names, opacities):
    return {
        "Format": otTables.PaintFormat.PaintColrLayers,
        "Layers": [
            {
                "Format": otTables.PaintFormat.PaintGlyph,
                "Paint": {"Format": otTables.PaintFormat.PaintSolid, "PaletteIndex": FOREGROUND, "Alpha": opacity},
                "Glyph": name,
            }
            for name, opacity in zip(layer_names, opacities)
        ],
    }


def build():
    glyphs = {".notdef": TTGlyphPen(None).glyph()}
    cmap = {}
    colour_glyphs = {}
    for name, (codepoint, svg_name) in ICONS.items():
        layers = layers_of(BRAND / svg_name)
        glyphs[name] = outline(d for d, _ in layers)
        cmap[codepoint] = name
        if all(opacity == 1 for _, opacity in layers):
            continue
        layer_names = [f"{name}.layer{index}" for index in range(len(layers))]
        for layer_name, (d, _) in zip(layer_names, layers):
            glyphs[layer_name] = outline([d])
        colour_glyphs[name] = colour_layers(layer_names, [opacity for _, opacity in layers])

    builder = FontBuilder(UNITS_PER_EM, isTTF=True)
    builder.setupGlyphOrder(list(glyphs))
    builder.setupCharacterMap(cmap)
    builder.setupGlyf(glyphs)
    builder.setupHorizontalMetrics({name: (UNITS_PER_EM, glyph.xMin if glyph.numberOfContours else 0)
                                    for name, glyph in glyphs.items()})
    builder.setupHorizontalHeader(ascent=UNITS_PER_EM, descent=0)
    builder.setupNameTable({"familyName": FAMILY, "styleName": "Regular"})
    builder.setupOS2(sTypoAscender=UNITS_PER_EM, sTypoDescender=0, usWinAscent=UNITS_PER_EM, usWinDescent=0)
    builder.setupPost()
    builder.font["CPAL"] = buildCPAL([[(0.0, 0.0, 0.0, 1.0)]])
    builder.font["COLR"] = buildCOLR(colour_glyphs, version=1)
    builder.save(OUTPUT)


if __name__ == "__main__":
    build()
