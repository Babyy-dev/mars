pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: chip

    property Item frame: parent
    property bool carried: false
    property bool focused: false
    property real corner: Tokens.small
    readonly property bool hovered: hand.containsMouse
    default property alias content: held.data

    signal grabbed(real x)
    signal dragged(real x)
    signal dropped()

    function along(x: real): real {
        return hand.mapToItem(chip.frame, x, 0).x
    }

    Spring { id: lift; feel: Feels.press; target: chip.carried ? 1 : 0 }

    Item {
        id: body
        anchors.fill: parent
        scale: 1 + Tokens.chipLift * lift.value

        Shadow {
            card: ground
            radius: chip.corner
            layers: Tokens.shadowLifted
            room: Tokens.shadowLiftedRoom
            opacity: lift.value
            visible: opacity > 0.01
        }
        RoundedBox {
            id: ground
            anchors.fill: parent
            radius: chip.corner
            color: chip.carried ? Theme.mix(Theme.bg, Theme.fg, Tokens.hover)
                 : Theme.alpha(Theme.fg, chip.hovered ? Tokens.selected : Tokens.fill)
            border.width: 1
            border.color: Theme.alpha(Theme.fg, chip.hovered || chip.carried ? Tokens.hairlineAlpha : Tokens.divider)
            Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
        }
        Item {
            id: held
            anchors.fill: parent
        }
        FocusRing {
            visible: chip.focused
            around: ground
            cornerRadius: chip.corner
        }
    }

    MouseArea {
        id: hand
        anchors.fill: parent
        hoverEnabled: true
        preventStealing: true
        cursorShape: chip.carried ? Qt.ClosedHandCursor : Qt.OpenHandCursor
        onPressed: mouse => chip.grabbed(chip.along(mouse.x))
        onPositionChanged: mouse => {
            if (pressed)
                chip.dragged(chip.along(mouse.x))
        }
        onReleased: chip.dropped()
        onCanceled: chip.dropped()
    }
}
