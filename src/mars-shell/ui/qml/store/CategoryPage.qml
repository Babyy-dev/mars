pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: categoryPage

    required property var category
    signal aimed(Item source, list<Item> parts, real corner, string id)
    signal picked(Item source, list<Item> parts, real corner, string id)
    signal installAsked(string id)

    property string chip: ""
    property int cursor: -1
    readonly property string categoryId: category?.id ?? ""
    readonly property var chips: category?.chips ?? []
    readonly property string listed: chip === "" ? Core.segment(categoryId) : `${Core.segment(categoryId)}/${Core.segment(chip)}`
    readonly property int shownCount: categoryTopic.rows ? categoryTopic.rows.count : 0
    readonly property real columnWidth: Math.min(Tokens.storePageWidth, width - 2 * Tokens.storePageX)
    readonly property real columnX: (width - columnWidth) / 2
    readonly property int across: columnWidth >= 2 * Tokens.storeRowLeast + Tokens.storeGap ? 2 : 1
    readonly property real cellWidth: (columnWidth - (across - 1) * Tokens.storeGap) / across

    function cursorStep(event: var): int {
        if (event.key === Qt.Key_Left)
            return -1
        if (event.key === Qt.Key_Right)
            return 1
        const sideways = event.key === Qt.Key_Tab || event.key === Qt.Key_Backtab
        return ListKeys.step(event) * (sideways ? 1 : across)
    }
    function moveCursor(to: int): void {
        if (shownCount === 0)
            return
        cursor = Math.max(0, Math.min(shownCount - 1, to))
        const pairIndex = Math.floor(cursor / across)
        rowList.reveal(pairIndex)
        const pair = rowList.itemAt(pairIndex) as RowPair
        pair?.rowAt(cursor % across)?.forceActiveFocus()
    }

    onCategoryIdChanged: {
        chip = ""
        cursor = -1
        rowList.toTop()
    }

    Keys.onPressed: event => {
        const step = categoryPage.cursorStep(event)
        if (step === 0)
            return
        event.accepted = true
        categoryPage.moveCursor(categoryPage.cursor < 0 ? 0 : categoryPage.cursor + step)
    }

    Topic {
        id: categoryTopic
        name: categoryPage.categoryId !== "" ? `store.category/${categoryPage.listed}` : ""
    }

    RowLines {
        id: lines
        rows: categoryTopic.rows
        across: categoryPage.across
    }

    ScrollList {
        id: rowList
        anchors.fill: parent
        indent: categoryPage.columnX
        reuseItems: true
        model: lines
        header: Column {
            width: categoryPage.columnWidth
            topPadding: Tokens.storePageTop
            bottomPadding: Tokens.storeGap
            spacing: Tokens.storeTitleBelow

            Txt {
                width: parent.width
                role: "display"
                wrapMode: Text.Wrap
                text: categoryPage.category?.name ?? ""
            }
            PillRow {
                width: parent.width
                visible: categoryPage.chips.length > 0
                choices: [{ key: "", name: "All" }].concat(categoryPage.chips.map(subcategory => ({ key: subcategory.id, name: subcategory.name })))
                chosen: categoryPage.chip
                onPicked: key => categoryPage.chip = key
            }
            Txt {
                width: parent.width
                visible: categoryTopic.ready && categoryPage.shownCount === 0
                topPadding: Tokens.storeEmptyPad
                bottomPadding: Tokens.storeEmptyPad
                role: "empty"
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: "No apps here yet"
            }
        }
        footer: Item { height: Tokens.storePageBottom }
        delegate: RowPair {
            cellWidth: categoryPage.cellWidth
            onReached: rowIndex => categoryPage.cursor = rowIndex
            onAimed: (source, parts, corner, id) => categoryPage.aimed(source, parts, corner, id)
            onPicked: (source, parts, corner, id) => categoryPage.picked(source, parts, corner, id)
            onInstallAsked: id => categoryPage.installAsked(id)
        }
    }
}
