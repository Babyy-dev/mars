pragma ComponentBehavior: Bound
import QtQuick

DragHandler {
    id: swipe

    readonly property real reach: 40
    readonly property real drift: 24
    property bool spent: false
    signal swiped(int direction)

    target: null
    acceptedDevices: PointerDevice.TouchScreen
    onActiveChanged: if (active) spent = false
    onActiveTranslationChanged: {
        if (spent)
            return
        if (Math.abs(activeTranslation.y) > drift) {
            spent = true
            return
        }
        if (Math.abs(activeTranslation.x) < reach)
            return
        spent = true
        swiped(activeTranslation.x < 0 ? -1 : 1)
    }
}
