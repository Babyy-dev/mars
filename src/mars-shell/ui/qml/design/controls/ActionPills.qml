pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: actions
    default property alias pills: row.data
    height: row.height + Tokens.pad
    Row {
        id: row
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        spacing: Tokens.controlGap
    }
}
