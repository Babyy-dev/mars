pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: clock

    property bool iconShown: true
    readonly property real inset: 6

    width: clockRow.implicitWidth + 2 * inset
    height: Tokens.barModuleHeight

    Tint {
        anchors.fill: parent
        radius: Tokens.small
        level: clockMouse.containsMouse ? Tokens.hoverBare : 0
    }
    Row {
        id: clockRow
        x: clock.inset
        height: parent.height
        spacing: Tokens.controlGap
        Txt {
            height: parent.height
            font.pixelSize: Tokens.secondary
            text: Clock.format("%a %-d %b", Clock.minute)
        }
        Txt {
            height: parent.height
            font.pixelSize: Tokens.secondary
            num: true
            text: Clock.format("%H:%M", Clock.minute)
        }
    }
    MouseArea {
        id: clockMouse
        anchors.fill: parent
        hoverEnabled: true
        acceptedButtons: Qt.AllButtons
        cursorShape: Qt.PointingHandCursor
        onReleased: if (containsMouse) Shell.dispatch("toggle", "calendar")
    }
}
