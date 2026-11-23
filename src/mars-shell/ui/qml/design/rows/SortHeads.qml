pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: sortHeads

    property Flickable within: null
    property var columns: []
    property string sortKey
    property string nameKey: "name"
    property string nameText: "Name"
    signal picked(string key)

    readonly property real tall: 34
    readonly property real rowLeadWidth: 28
    readonly property real stuckBy: within ? Math.max(0, within.contentY - y) : 0

    implicitHeight: tall
    z: 2
    transform: Translate { y: sortHeads.stuckBy }

    Rectangle {
        anchors.fill: parent
        visible: sortHeads.stuckBy > 0
        color: Theme.bg
    }
    Hairline {
        anchors.bottom: parent.bottom
        width: parent.width
    }
    SortLabel {
        x: Tokens.pad + sortHeads.rowLeadWidth + Tokens.pad - Tokens.controlGap
        anchors.verticalCenter: parent.verticalCenter
        text: sortHeads.nameText
        on: sortHeads.sortKey === sortHeads.nameKey
        onPicked: sortHeads.picked(sortHeads.nameKey)
    }
    ColumnCells {
        anchors.right: parent.right
        anchors.rightMargin: Tokens.pad
        height: parent.height
        heads: true
        chevronRoom: true
        values: sortHeads.columns
        sortKey: sortHeads.sortKey
        onPicked: key => sortHeads.picked(key)
    }
}
