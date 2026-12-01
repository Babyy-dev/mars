pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: stage

    property bool takesPresses: true
    readonly property color ink: Qt.rgba(1, 1, 1, inkAlpha)
    readonly property color subInk: Qt.rgba(1, 1, 1, subAlpha)
    readonly property color field: Qt.rgba(1, 1, 1, fieldAlpha)
    readonly property real inkAlpha: 0.92
    readonly property real subAlpha: 0.6
    readonly property real fieldAlpha: 0.10
    readonly property real groundAlpha: 0.97
    color: Qt.rgba(0.043, 0.051, 0.063, groundAlpha)

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
        hoverEnabled: true
        enabled: stage.takesPresses
    }
}
