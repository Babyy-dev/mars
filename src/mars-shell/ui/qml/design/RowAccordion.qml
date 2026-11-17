pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: accordion

    required property ScrollBox box
    property string opened
    property SettingsRow openedRow: null

    function toggle(row: SettingsRow, key: string): void {
        const before = openedRow
        opened = opened === key ? "" : key
        openedRow = opened === "" ? null : row
        if (openedRow)
            Qt.callLater(() => accordion.reveal(row, before))
    }
    function reveal(row: SettingsRow, before: SettingsRow): void {
        const top = row.mapToItem(accordion.box.flick.contentItem, 0, 0).y
        const above = before && before !== row && before.mapToItem(accordion.box.flick.contentItem, 0, 0).y < top
        const closing = above && before.detailItem ? before.detailItem.implicitHeight : 0
        const height = row.sep + row.bodyHeight + (row.detailItem ? row.detailItem.implicitHeight : 0)
        accordion.box.intoView(top - closing, top - closing + height, true)
    }
}
