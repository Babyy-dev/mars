pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: body

    required property FileBrowser browser
    required property FileKeys keys
    readonly property bool columns: browser.inColumns
    readonly property bool grid: browser.view === "grid" && !columns
    readonly property bool justNow: browser.justNowShown && browser.placesMode === "open" && browser.folder !== "" && !browser.searching && !columns
    readonly property bool paneFits: width - Tokens.pickerPreviewLeast - 1 >= Tokens.pickerListLeast
    readonly property real paneWidth: browser.previewShown && !columns && paneFits ? previewEdge.paneWidth : 0

    function reveal(index: int): void { (shown.item as FolderView)?.reveal(index) }
    function moves(event: KeyEvent): bool {
        const view = shown.item as FolderView
        return (view?.key(event) ?? false) || body.keys.handle(event, view?.across ?? 1)
    }
    function itemAt(index: int): Item { return (shown.item as FolderView)?.itemAt(index) ?? body }

    activeFocusOnTab: true
    Accessible.role: Accessible.List
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Escape && body.browser.searching) {
            body.browser.clearSearch()
            event.accepted = true
            return
        }
        if (event.key === Qt.Key_Backtab) {
            ListKeys.leaveBack(body)
            event.accepted = true
            return
        }
        event.accepted = body.moves(event)
    }

    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.AllButtons
        onPressed: mouse => {
            body.forceActiveFocus()
            if (mouse.button === Qt.RightButton)
                body.browser.menu.popup(body, mouse.x, mouse.y, body.browser.fileMenu.choicesFor(null), "")
            else
                body.browser.chosen = []
        }
    }

    FileCarry {
        anchors.fill: listSide
        browser: body.browser
        into: body.browser.canChange ? body.browser.folder : ""
    }
    Column {
        id: listSide
        width: body.width - body.paneWidth - (body.paneWidth > 0 ? 1 : 0)
        height: body.height

        JustNow {
            id: strip
            browser: body.browser
            width: listSide.width
            following: body.justNow
        }
        Loader {
            id: shown
            width: listSide.width
            height: listSide.height - strip.height - (endNote.visible ? endNote.height : 0)
            sourceComponent: body.columns ? columnsView : body.grid ? gridView : listView
        }
        Footer {
            id: endNote
            visible: body.browser.endNote !== "" && !body.columns
            bottomPadding: Tokens.pad
            text: body.browser.endNote
        }
    }
    Hairline {
        x: listSide.width
        vertical: true
        height: body.height
        visible: body.paneWidth > 0
    }
    PreviewPane {
        x: listSide.width + 1
        width: body.paneWidth
        height: body.height
        visible: body.paneWidth > 0
        browser: body.browser
    }
    PaneEdge {
        id: previewEdge
        name: "files.preview"
        standard: Tokens.pickerPreview
        least: Tokens.pickerPreviewLeast
        most: Tokens.pickerPreviewWidest
        room: body.width - Tokens.pickerListLeast - 1
        growsLeft: true
        x: listSide.width - width / 2
        height: body.height
        visible: body.paneWidth > 0
    }

    Component { id: listView; FolderList { browser: body.browser } }
    Component { id: gridView; FolderGrid { browser: body.browser } }
    Component { id: columnsView; FolderColumns { browser: body.browser } }
}
