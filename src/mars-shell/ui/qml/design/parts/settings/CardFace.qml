pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: face

    property bool chosen: false
    readonly property real haloAlpha: 0.25

    radius: Tokens.control
    border.width: chosen ? Tokens.chosenRing : 1
    border.color: chosen ? Theme.accent : Theme.alpha(Theme.fg, Tokens.divider)

    RoundedBox {
        visible: face.chosen
        x: -Tokens.chosenRingGap
        y: -Tokens.chosenRingGap
        width: face.width + 2 * Tokens.chosenRingGap
        height: face.height + 2 * Tokens.chosenRingGap
        radius: face.radius + Tokens.chosenRingGap
        color: "transparent"
        border.width: Tokens.chosenRingGap
        border.color: Theme.alpha(Theme.accent, face.haloAlpha)
    }
}
