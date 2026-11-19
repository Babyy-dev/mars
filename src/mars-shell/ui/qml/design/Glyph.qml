pragma ComponentBehavior: Bound
import QtQuick

Text {
    color: Theme.alpha(Theme.fg, Tokens.glyphAlpha)
    font.family: Tokens.fontGlyph
    font.pixelSize: Tokens.glyph
    font.weight: Tokens.weight
    renderType: Text.NativeRendering
    verticalAlignment: Text.AlignVCenter
    horizontalAlignment: Text.AlignHCenter
}
