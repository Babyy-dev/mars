pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    required property int beat
    readonly property real faintest: 1 / 255

    width: 1
    height: 1
    color: Qt.rgba(0, 0, 0, (1 + beat % 2) * faintest)
}
