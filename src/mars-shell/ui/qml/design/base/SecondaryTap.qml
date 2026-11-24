import QtQuick

TapHandler {
    id: click

    property bool holds: true
    signal asked(real x, real y)

    gesturePolicy: TapHandler.ReleaseWithinBounds
    acceptedButtons: Qt.RightButton
    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
    onTapped: (point, button) => asked(point.position.x, point.position.y)

    property TapHandler hold: TapHandler {
        parent: click.parent
        enabled: click.enabled && click.holds
        acceptedDevices: PointerDevice.TouchScreen
        onLongPressed: click.asked(click.hold.point.position.x, click.hold.point.position.y)
    }
}
