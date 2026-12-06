pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: bar

    property string line
    property string place
    signal clicked()

    readonly property real padX: 12
    readonly property real padY: 6
    readonly property real above: 6
    readonly property real below: 2
    readonly property real markSize: Tokens.title
    readonly property real markGap: 10
    readonly property real hoverAlpha: 0.1

    implicitHeight: above + Math.max(words.implicitHeight, mark.implicitHeight) + 2 * padY + below

    RoundedBox {
        y: bar.above
        width: bar.width
        height: bar.height - bar.above - bar.below
        radius: Tokens.control
        color: Theme.alpha(Theme.fg, hover.hovered ? bar.hoverAlpha : Tokens.fill)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
        Row {
            x: bar.padX
            width: parent.width - 2 * bar.padX
            height: parent.height
            spacing: bar.markGap
            Glyph {
                id: mark
                height: parent.height
                text: Tokens.glyphPin
                color: Theme.accent
                font.pixelSize: bar.markSize
            }
            Txt {
                id: words
                height: parent.height
                width: parent.width - mark.width - (count.visible ? count.width + bar.markGap : 0) - bar.markGap
                text: bar.line
                elide: Text.ElideRight
                size: Tokens.secondary
            }
            Txt {
                id: count
                visible: bar.place !== ""
                height: parent.height
                role: "caption"
                num: true
                text: bar.place
            }
        }
    }
    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: bar.clicked()
    }
}
