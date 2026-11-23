pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: grip

    property int edges: Qt.BottomEdge | Qt.RightEdge
    readonly property real restingAlpha: Tokens.quietAlpha
    readonly property real hoveredAlpha: Tokens.focusAlpha

    implicitWidth: Tokens.resizeGrip
    implicitHeight: Tokens.resizeGrip

    Glyph {
        anchors.fill: parent
        text: Tokens.glyphResize
        font.pixelSize: Tokens.resizeGrip
        color: Theme.alpha(Theme.fg, hover.hovered ? grip.hoveredAlpha : grip.restingAlpha)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }
    HoverHandler { id: hover; cursorShape: Qt.SizeFDiagCursor }
    MouseArea {
        anchors.fill: parent
        preventStealing: true
        onPressed: grip.Window.window?.startSystemResize(grip.edges)
    }
}
