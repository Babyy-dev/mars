pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: card

    property bool mine: false
    property bool clickable: false
    property real pad: padAround
    property string tip
    default property alias content: inner.data
    signal clicked()

    readonly property real padAround: 8
    readonly property real reach: 4
    readonly property real above: 2
    readonly property real below: 4
    readonly property real groundAlpha: 0.06
    readonly property real mineAlpha: 0.28
    readonly property real hoverAlpha: 0.1
    readonly property real placeShare: 0.5
    readonly property real wideMostShare: 0.6
    readonly property real wordsPadY: 8
    readonly property real wordsPadX: 10
    readonly property real pageAlpha: 1

    implicitWidth: inner.childrenRect.width + 2 * pad
    implicitHeight: inner.childrenRect.height + 2 * pad

    Rectangle {
        anchors.fill: parent
        radius: Tokens.control
        color: hover.hovered && card.clickable ? Theme.alpha(Theme.fg, card.hoverAlpha)
             : card.mine ? Theme.alpha(Theme.bg, card.mineAlpha) : Theme.alpha(Theme.fg, card.groundAlpha)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
    }
    Item {
        id: inner
        x: card.pad
        y: card.pad
        width: card.width - 2 * card.pad
        height: card.height - 2 * card.pad
    }
    HoverHandler {
        id: hover
        cursorShape: card.clickable ? Qt.PointingHandCursor : Qt.ArrowCursor
        onHoveredChanged: hovered && card.tip !== "" ? Tip.hover(card, card.tip) : Tip.leave(card)
    }
    TapHandler {
        enabled: card.clickable
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: card.clicked()
    }
}
