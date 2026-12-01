pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: ring

    property real corner: Tokens.control
    property bool chosen: false
    property bool hovered: false
    property bool aimed: false
    property color tint: Theme.accent
    readonly property real reach: Tokens.chosenRing + Tokens.chosenRingGap

    anchors.fill: parent
    anchors.margins: -reach
    radius: corner + reach
    color: "transparent"
    border.width: Tokens.chosenRing
    border.color: aimed ? Theme.alpha(Theme.fg, Tokens.focusRingAlpha)
                : chosen ? tint
                : hovered ? Theme.alpha(Theme.fg, Tokens.quietAlpha)
                : Theme.alpha(ring.tint, 0)
    Behavior on border.color { ColorAnimation { duration: Tokens.stateMs } }
}
