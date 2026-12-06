pragma ComponentBehavior: Bound
import QtQuick

Text {
    id: glyph
    property string tone: ""

    color: tone === "accent" ? Theme.accent : Theme.alpha(Theme.fg, Tokens.glyphAlpha)
    font.family: Tokens.glyphFamily(glyph.text)
    font.pixelSize: Tokens.glyph
    font.weight: Tokens.weight
    renderType: Text.NativeRendering
    verticalAlignment: Text.AlignVCenter
    horizontalAlignment: Text.AlignHCenter
}
