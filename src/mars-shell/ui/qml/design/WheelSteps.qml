pragma ComponentBehavior: Bound
import QtQuick

MouseArea {
    id: wheelSteps

    signal stepped(int by)

    acceptedButtons: Qt.NoButton
    property real _travel: 0

    onWheel: wheel => {
        if (wheel.angleDelta.y === 0) {
            wheel.accepted = false
            return
        }
        _travel += wheel.angleDelta.y
        while (Math.abs(_travel) >= Tokens.wheelNotch) {
            const upward = _travel > 0
            _travel -= upward ? Tokens.wheelNotch : -Tokens.wheelNotch
            wheelSteps.stepped(upward ? -1 : 1)
        }
    }
}
