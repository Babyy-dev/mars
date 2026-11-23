pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: cells

    property var values: []
    property bool heads: false
    property string sortKey
    property Component end: null
    property bool chevronRoom: false
    property bool quiet: false
    property bool busy: false
    signal picked(string key)

    readonly property real cellWidth: 76
    readonly property real endWidth: 56
    readonly property real chevronWidth: Tokens.chevronWidth + Tokens.chevronGap

    spacing: Tokens.gap

    Repeater {
        model: cells.values.length
        Item {
            id: cell
            required property int index
            readonly property var value: cells.values[index] ?? ({})
            width: cells.cellWidth
            implicitHeight: cells.heads ? head.implicitHeight : shown.implicitHeight
            height: cells.heads ? cells.height : implicitHeight
            anchors.verticalCenter: parent.verticalCenter
            SortLabel {
                id: head
                visible: cells.heads
                width: parent.width
                height: parent.height
                alignRight: true
                text: cell.value.text ?? ""
                on: cells.sortKey !== "" && cells.sortKey === cell.value.key
                onPicked: cells.picked(cell.value.key ?? "")
            }
            Column {
                id: shown
                visible: !cells.heads
                width: parent.width
                anchors.verticalCenter: parent.verticalCenter
                Txt {
                    width: parent.width
                    horizontalAlignment: Text.AlignRight
                    num: true
                    color: cells.quiet || cell.value.quiet ? Theme.alpha(Theme.fg, Tokens.tertiaryAlpha) : Theme.fg
                    text: cell.value.text ?? ""
                }
                Txt {
                    width: parent.width
                    visible: (cell.value.under ?? "") !== ""
                    horizontalAlignment: Text.AlignRight
                    num: true
                    role: "caption"
                    text: cell.value.under ?? ""
                }
            }
        }
    }
    Item {
        width: cells.endWidth + (cells.chevronRoom ? cells.chevronWidth : 0)
        height: Math.max(1, endLoader.height)
        anchors.verticalCenter: parent.verticalCenter
        Loader {
            id: endLoader
            anchors.right: parent.right
            anchors.rightMargin: cells.chevronRoom ? cells.chevronWidth : 0
            enabled: !cells.busy
            sourceComponent: cells.end
            active: cells.end !== null
        }
        Spinner {
            x: endLoader.item ? endLoader.x + (endLoader.width - width) / 2 : endLoader.x - width
            anchors.verticalCenter: parent.verticalCenter
            visible: cells.busy
            spinning: cells.busy
        }
    }
}
