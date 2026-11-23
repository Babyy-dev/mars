pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: button

    property real progress: -1
    signal clicked()

    implicitWidth: Tokens.pickerTool
    implicitHeight: Tokens.pickerTool
    enabled: progress >= 0

    Tint {
        anchors.fill: parent
        radius: width / 2
        level: tap.pressed ? Tokens.selected : hover.hovered ? Tokens.hover : 0
    }
    ProgressRing {
        anchors.centerIn: parent
        width: Tokens.placeRing
        height: Tokens.placeRing
        progress: button.progress
    }
    HoverHandler { id: hover }
    TapHandler {
        id: tap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: button.clicked()
    }
}
