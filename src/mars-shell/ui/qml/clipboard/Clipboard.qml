pragma ComponentBehavior: Bound
import QtQuick
import QtQml.Models

Popover {
    id: clipboard
    name: "clipboard"
    hangs: false
    seenUntilGone: true

    readonly property int cardWidth: 800
    readonly property int listHeight: 339
    readonly property real top: 0.2
    readonly property real dropBelowTop: 50
    readonly property int pageRows: 6

    property int sel: 0
    property string selectedId: ""
    property string query: ""
    property string pasteAfterGone: ""

    readonly property string loadState: history.data.state ?? "off"
    readonly property int total: entries.rows ? entries.rows.count : 0
    readonly property int matchCount: matchingRows.count

    Topic { id: history; name: "clipboard" }
    Topic { id: entries; name: "clipboard.items" }

    DelegateModel {
        id: matching
        model: entries.rows
        filterOnGroup: "matching"
        groups: DelegateModelGroup {
            id: matchingRows
            name: "matching"
            includeByDefault: true
        }
        delegate: ClipRow {
            selected: row.id === clipboard.selectedId
            onClicked: clipboard.choose(row.id, true)
        }
    }

    function narrow(text: string): void {
        query = text
        refilter()
        startAtTop()
    }

    function refilter(): void {
        const words = query.toLowerCase().split(/\s+/).filter(word => word !== "")
        const all = matching.items
        for (let i = 0; i < all.count; ++i) {
            const entry = all.get(i)
            entry.inMatching = words.every(word => entry.model.row.haystack.includes(word))
        }
        select(sel)
    }

    function startAtTop(): void {
        rows.toTop()
        select(0)
    }

    function select(index: int): void {
        sel = Math.max(0, Math.min(matchCount - 1, index))
        selectedId = matchCount > 0 ? matchingRows.get(sel).model.row.id : ""
        if (matchCount > 0)
            rows.reveal(sel)
    }

    function choose(id: string, paste: bool): void {
        if (id === "")
            return
        if (paste)
            pasteAfterGone = id
        else
            Core.call("clipboard.copy", { id: id }, Core.logged("clipboard: copy"))
        close()
    }

    function remove(): void {
        if (selectedId !== "")
            Core.call("clipboard.delete", { id: selectedId }, Core.logged("clipboard: delete"))
    }

    function key(event: var): void {
        const ctrl = (event.modifiers & Qt.ControlModifier) !== 0
        const shift = (event.modifiers & Qt.ShiftModifier) !== 0
        const k = event.key
        if (k === Qt.Key_Down || k === Qt.Key_Tab || (ctrl && k === Qt.Key_J))
            select(sel + 1)
        else if (k === Qt.Key_Up || k === Qt.Key_Backtab || (ctrl && k === Qt.Key_K))
            select(sel - 1)
        else if (k === Qt.Key_PageDown || k === Qt.Key_PageUp)
            select(sel + (k === Qt.Key_PageDown ? pageRows : -pageRows))
        else if (k === Qt.Key_Return || k === Qt.Key_Enter)
            choose(selectedId, !shift)
        else if (k === Qt.Key_Delete && search.input.cursorPosition === search.text.length)
            remove()
        else
            return
        event.accepted = true
    }
    onKeyPressed: event => key(event)

    Connections {
        target: entries.rows
        function onModelReset() {
            clipboard.refilter()
            clipboard.startAtTop()
        }
        function onCountChanged() { clipboard.refilter() }
    }

    onOpening: {
        presence.x = Math.round((width - cardWidth) / 2)
        presence.y = Math.floor(height * top) + dropBelowTop
        presence.origin = Qt.point(0.5, 0.35)
        pasteAfterGone = ""
        search.setText("")
        narrow("")
        search.focusField()
    }
    onGone: {
        if (pasteAfterGone !== "")
            Core.call("clipboard.paste", { id: pasteAfterGone }, Core.logged("clipboard: paste"))
        pasteAfterGone = ""
    }

    Glass {
        padded: true
        width: clipboard.cardWidth
        height: column.implicitHeight + 2 * Tokens.pad + 2

        Column {
            id: column
            width: clipboard.cardWidth - 2 * Tokens.pad - 2

            Field {
                id: search
                objectName: "clipboard.search"
                width: parent.width
                kind: "hero"
                placeholder: "Search clipboard…"
                onEdited: text => clipboard.narrow(text)
                onKeyPressed: event => clipboard.key(event)
            }

            Divider {}

            Item {
                width: parent.width
                height: clipboard.listHeight

                ScrollList {
                    id: rows
                    anchors.fill: parent
                    model: matching
                }
                Txt {
                    visible: clipboard.matchCount === 0
                    anchors.centerIn: parent
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    role: "empty"
                    text: clipboard.emptyText
                }
            }

            Divider {}

            KeyHints {
                count: clipboard.loadState !== "ready" ? ""
                     : clipboard.query !== "" ? `${clipboard.matchCount}/${clipboard.total}`
                     : `${clipboard.total} ${clipboard.total === 1 ? "item" : "items"}`
            }
        }
    }

    readonly property string emptyText: loadState === "error" ? (history.data.error ?? "")
                                      : loadState !== "ready" ? ""
                                      : query !== "" ? "No matches"
                                      : "Clipboard is empty"
}
