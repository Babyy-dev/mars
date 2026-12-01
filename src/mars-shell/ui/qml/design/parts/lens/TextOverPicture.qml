pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: over

    property string text
    property color ground
    property color ink
    property real size: Tokens.body
    readonly property int bleed: 3
    readonly property real corner: Tokens.small
    readonly property real overflow: 1.1
    readonly property int smallest: 7

    RoundedBox {
        x: -over.bleed
        y: -over.bleed
        width: over.width + 2 * over.bleed
        height: over.height + 2 * over.bleed
        radius: over.corner
        color: over.ground
    }

    Text {
        id: words
        width: over.width
        height: over.height * over.overflow
        y: Math.max(0, (over.height - contentHeight) / 2)
        text: over.text
        color: over.ink
        wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        fontSizeMode: Text.VerticalFit
        minimumPixelSize: over.smallest
        font.family: Tokens.fontText
        font.pixelSize: Math.max(over.smallest, Math.round(over.size))
        renderType: Text.QtRendering
    }
}
