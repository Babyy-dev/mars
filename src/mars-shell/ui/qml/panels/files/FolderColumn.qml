pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: column

    required property FileBrowser browser
    required property string path
    property string next: ""
    property bool current: false
    readonly property RowModel rows: listing.rows
    signal picked(var row)
    signal menuAsked(var row, Item at, real x, real y)
    signal resized(real wanted, bool all)
    signal fitAsked()

    function reveal(index: int): void { scroller.reveal(index) }
    function itemAt(index: int): Item { return scroller.itemAt(index) }

    Topic { id: listing; name: column.browser.folderTopic(column.path) }

    FileCarry {
        anchors.fill: parent
        browser: column.browser
        into: column.current || column.browser.inArchive ? "" : column.path
    }
    ScrollList {
        id: scroller
        x: Tokens.relatedGap
        width: column.width - 2 * Tokens.relatedGap - 1
        height: column.height
        model: listing.rows
        delegate: FileRow {
            id: entry
            required property var row
            width: scroller.width
            browser: column.browser
            file: row
            compact: true
            picks: true
            ancestor: !column.current
            chosenHere: column.current ? browser.isChosen(row.path) : row.path === column.next
            onPicked: column.picked(row)
            onMenuAsked: (x, y) => column.menuAsked(row, entry, x, y)
        }
    }
    FolderState {
        x: Tokens.relatedGap
        width: scroller.width
        visible: column.current && listing.rows.count === 0 && due
        browser: column.browser
    }
    Hairline {
        x: column.width - 1
        vertical: true
        height: column.height
    }
    ColumnGrip {
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        size: column.width
        onResized: (wanted, all) => column.resized(wanted, all)
        onFitAsked: column.fitAsked()
    }
}
