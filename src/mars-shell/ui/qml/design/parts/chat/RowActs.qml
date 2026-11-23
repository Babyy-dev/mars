pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: acts

    property bool shown: false
    readonly property real margin: 4

    leftPadding: margin
    rightPadding: margin
    opacity: shown ? 1 : 0
    enabled: shown
    Behavior on opacity { NumberAnimation { duration: Tokens.stateMs } }
}
