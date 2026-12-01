pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: row
    property bool selected: false
    property bool held: false
    property int clickModifiers: Qt.NoModifier
    readonly property bool hovered: hover.hovered
    default property alias content: body.data
    signal clicked()
    signal menuAsked(real x, real y)

    readonly property real padY: 9
    property real padX: Tokens.rowPad
    readonly property real rowGap: 1

    Keys.onPressed: event => {
        if (ListKeys.activates(event)) {
            event.accepted = true
            row.clickModifiers = event.modifiers
            row.clicked()
        } else if (ListKeys.asksMenu(event)) {
            event.accepted = true
            row.menuAsked(row.padX, row.height)
        }
    }
    Accessible.role: Accessible.ListItem
    Accessible.selectable: true
    Accessible.selected: row.selected
    Accessible.onPressAction: row.clicked()

    width: parent ? parent.width : implicitWidth
    implicitHeight: body.childrenRect.height + 2 * (padY + rowGap)
    implicitWidth: body.childrenRect.width + 2 * padX

    ChoiceTint {
        anchors.fill: parent
        anchors.topMargin: row.rowGap
        anchors.bottomMargin: row.rowGap
        chosen: row.selected
        hovered: hover.hovered
        cursor: row.held || row.activeFocus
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
        id: tap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: {
            row.clickModifiers = tap.point.modifiers
            row.clicked()
        }
    }
}
