pragma ComponentBehavior: Bound
import QtQuick

FolderView {
    id: folderList

    readonly property var heads: [
        { key: "name", name: "Name" },
        { key: "modified", name: "Modified" },
        { key: "size", name: "Size" },
        { key: "kind", name: "Kind" },
    ]
    readonly property bool grouped: browser.folder === "" && !browser.searching
    readonly property list<int> detailWidths: [browser.zoomed(Tokens.pickerModifiedColumn), browser.zoomed(Tokens.pickerSizeColumn), browser.zoomed(Tokens.pickerKindColumn)]
    readonly property real cellsWidth: width - 2 * Tokens.pad - 2 * Tokens.relatedGap
    readonly property int details: {
        let room = cellsWidth - browser.zoomed(Tokens.pickerColumnLeast)
        let fitting = 0
        while (fitting < detailWidths.length && room >= detailWidths[fitting] + Tokens.trailGap) {
            room -= detailWidths[fitting] + Tokens.trailGap
            fitting++
        }
        return fitting
    }
    readonly property list<real> widths: {
        const shown = detailWidths.slice(0, details)
        return [shown.reduce((rest, detail) => rest - detail - Tokens.trailGap, cellsWidth)].concat(shown)
    }

    function reveal(index: int): void { scroller.reveal(index) }
    function itemAt(index: int): Item { return scroller.itemAt(index) }
    function sortBy(key: string): void {
        const now = browser.order.split("-")[0]
        browser.setOrder(now === key && !browser.order.endsWith("-desc") ? `${key}-desc` : key)
    }

    Row {
        id: heading
        x: Tokens.pad + Tokens.relatedGap
        height: folderList.browser.zoomed(Tokens.pickerRow)
        spacing: Tokens.trailGap
        visible: !folderList.grouped
        Repeater {
            model: folderList.heads.slice(0, folderList.widths.length)
            Item {
                id: head
                required property var modelData
                required property int index
                readonly property bool sorted: folderList.browser.order.split("-")[0] === modelData.key
                width: folderList.widths[index]
                height: heading.height
                Txt {
                    anchors.verticalCenter: parent.verticalCenter
                    anchors.right: head.modelData.key === "size" ? parent.right : undefined
                    role: "sub"
                    text: head.modelData.name + (head.sorted ? (folderList.browser.order.endsWith("-desc") ? " ↓" : " ↑") : "")
                }
                TapHandler {
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: folderList.sortBy(head.modelData.key)
                }
            }
        }
    }

    ScrollList {
        id: scroller
        y: heading.visible ? heading.height : 0
        width: folderList.width
        height: folderList.height - y
        model: folderList.browser.rows
        delegate: Column {
            id: entry
            required property var row
            required property int index
            readonly property string group: folderList.grouped ? Format.dayGroup(row.modified) : ""
            readonly property bool firstOfGroup: group !== "" && (index === 0 || Format.dayGroup(folderList.browser.rows.get(index - 1).modified) !== group)
            width: folderList.width
            leftPadding: Tokens.pad
            rightPadding: Tokens.pad
            visible: row.id !== ""
            height: visible ? implicitHeight : 0
            Header {
                visible: entry.firstOfGroup
                height: visible ? implicitHeight : 0
                first: entry.index === 0
                text: entry.group
            }
            FileRow {
                width: entry.width - entry.leftPadding - entry.rightPadding
                browser: folderList.browser
                file: entry.row
                index: entry.index
                widths: folderList.widths
            }
        }
    }

    FolderState {
        anchors.centerIn: parent
        visible: folderList.browser.fileCount === 0 && due
        browser: folderList.browser
    }
}
