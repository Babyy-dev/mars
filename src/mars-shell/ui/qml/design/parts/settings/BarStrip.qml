pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: strip

    property bool lifted: false
    readonly property real pillShare: lifted ? 0.2 : 0.13
    readonly property real pillInset: 0.22

    radius: lifted ? height / 2 : 0
    color: Theme.alpha(Theme.bg, Tokens.barStripAlpha)
    border.width: lifted ? 1 : 0
    border.color: Theme.alpha(Theme.fg, Tokens.hairlineAlpha)

    Shadow {
        visible: strip.lifted
        card: strip
        radius: strip.radius
        layers: Tokens.shadowLifted
        room: Tokens.shadowLiftedRoom
        z: -1
    }
    RoundedBox {
        anchors.centerIn: parent
        width: strip.width * strip.pillShare
        height: strip.height * (1 - 2 * strip.pillInset)
        radius: height / 2
        color: Theme.alpha(Theme.fg, Tokens.quietAlpha)
    }
}
