pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: strip

    property string closeTip
    property bool closable: true
    property real padLeft: padStart
    default property alias content: inner.data
    signal closed()

    readonly property real above: 6
    readonly property real padStart: 10
    readonly property real padEnd: 6
    readonly property real padY: 6

    implicitHeight: above + Math.max(inner.childrenRect.height, close.height) + 2 * padY

    Rectangle {
        y: strip.above
        width: strip.width
        height: strip.height - strip.above
        radius: Tokens.control
        color: Theme.alpha(Theme.fg, Tokens.fill)
    }
    Item {
        id: inner
        x: strip.padLeft
        y: strip.above + strip.padY
        width: (strip.closable ? close.x : strip.width - strip.padEnd) - x - Tokens.gap
        height: strip.height - y - strip.padY
    }
    Button {
        id: close
        visible: strip.closable
        kind: "icon"
        glyph: Tokens.glyphClose
        x: strip.width - width - strip.padEnd
        y: strip.above + (strip.height - strip.above - height) / 2
        onClicked: strip.closed()
        HoverHandler { onHoveredChanged: hovered ? Tip.hover(close, strip.closeTip) : Tip.leave(close) }
    }
}
