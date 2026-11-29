pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: pair

    required property var lineRows
    required property int firstRow
    required property real cellWidth
    signal aimed(Item source, list<Item> parts, real corner, string id)
    signal picked(Item source, list<Item> parts, real corner, string id)
    signal installAsked(string id)
    signal reached(int rowIndex)

    function rowAt(column: int): Item { return cells.itemAt(column) }

    spacing: Tokens.storeGap

    Repeater {
        id: cells
        model: pair.lineRows.length
        AppRow {
            id: cell
            required property int index
            width: pair.cellWidth
            row: pair.lineRows[cell.index]
            onActiveFocusChanged: if (activeFocus) pair.reached(pair.firstRow + cell.index)
            onAimed: (source, parts, corner, id) => pair.aimed(source, parts, corner, id)
            onPicked: (source, parts, corner, id) => pair.picked(source, parts, corner, id)
            onInstallAsked: id => pair.installAsked(id)
        }
    }
}
