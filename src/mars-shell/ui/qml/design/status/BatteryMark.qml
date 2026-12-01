pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: mark

    property real level: 0
    property bool charging: false
    property bool low: false
    property bool critical: false
    readonly property bool warning: !charging && (low || critical)
    readonly property real share: Tokens.unit(level / 100)
    readonly property real edge: 1
    readonly property real inset: 2 * edge
    readonly property color outline: critical && !charging ? Theme.alpha(Theme.red, Tokens.secondaryAlpha)
                                                           : Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
    readonly property color tone: charging ? Theme.green : warning ? Theme.red : Theme.fg

    implicitWidth: Tokens.batteryMarkWidth
    implicitHeight: Tokens.batteryMarkHeight

    RoundedBox {
        id: body
        width: mark.width - Tokens.batteryMarkNub - mark.edge
        height: mark.height
        radius: Tokens.small / 2
        color: "transparent"
        border.width: mark.edge
        border.color: mark.outline

        RoundedBox {
            readonly property real room: body.width - 2 * mark.inset
            visible: mark.level > 0
            x: mark.inset
            y: mark.inset
            width: Math.min(room, Math.max(Tokens.batteryFillLeast, room * mark.share))
            height: body.height - 2 * mark.inset
            radius: body.radius / 2
            color: mark.tone
        }

        Glyph {
            visible: mark.charging
            anchors.centerIn: parent
            text: Tokens.glyphBolt
            font.pixelSize: Tokens.batteryBolt
            color: Theme.green
            style: Text.Outline
            styleColor: Theme.bg
        }
    }

    RoundedBox {
        x: body.width + mark.edge
        width: Tokens.batteryMarkNub
        height: body.height / 3
        anchors.verticalCenter: body.verticalCenter
        radius: width / 2
        color: mark.outline
    }
}
