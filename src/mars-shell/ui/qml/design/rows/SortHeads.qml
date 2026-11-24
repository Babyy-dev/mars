pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: sortHeads

    property Flickable within: null
    property Item pin: null
    property real pinLine: 0
    property var columns: []
    property string sortKey
    property string nameKey: "name"
    property string nameText: "Name"
    signal picked(string key)

    readonly property real tall: 34
    readonly property real rowLeadWidth: 28
    readonly property bool pinned: within !== null && pin !== null && within.contentY > y - pinLine

    implicitHeight: tall

    Item {
        parent: sortHeads.pinned ? sortHeads.pin : sortHeads
        x: sortHeads.pinned ? sortHeads.x : 0
        width: sortHeads.width
        height: sortHeads.tall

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
}
