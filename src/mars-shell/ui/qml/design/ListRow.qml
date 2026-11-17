pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: row
    property bool selected: false
    property bool held: false
    readonly property bool hovered: hover.hovered
    default property alias content: body.data
    signal clicked()

    readonly property real padY: 9
    property real padX: Tokens.rowPad
    readonly property real rowGap: 1

    width: parent ? parent.width : implicitWidth
    implicitHeight: body.childrenRect.height + 2 * (padY + rowGap)
    implicitWidth: body.childrenRect.width + 2 * padX

    Tint {
        anchors.fill: parent
        anchors.topMargin: row.rowGap
        anchors.bottomMargin: row.rowGap
        radius: Tokens.inner
        visible: !row.selected
        level: hover.hovered || row.held ? Tokens.hover : 0
    }
    Rectangle {
        anchors.fill: parent
        anchors.topMargin: row.rowGap
        anchors.bottomMargin: row.rowGap
        radius: Tokens.inner
        visible: row.selected
        color: Theme.alpha(Theme.fg, Tokens.selected)
    }

    Item {
        id: body
        x: row.padX
        y: row.rowGap + row.padY
        width: row.width - 2 * row.padX
        height: row.height - 2 * (row.padY + row.rowGap)
    }

    HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: row.clicked()
    }
}
