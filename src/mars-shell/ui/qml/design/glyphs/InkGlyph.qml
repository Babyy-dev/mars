pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: mark

    property string text
    property color color: Theme.alpha(Theme.fg, Tokens.glyphAlpha)
    property int size: Tokens.glyph

    Glyph {
        id: shape
        text: mark.text
        color: mark.color
        font.pixelSize: mark.size
        TextMetrics { id: ink; font: shape.font; text: shape.text }
        x: (mark.width - ink.tightBoundingRect.width) / 2 - ink.tightBoundingRect.x
        y: (mark.height - ink.tightBoundingRect.height) / 2 - ink.tightBoundingRect.y - shape.baselineOffset
    }
}
