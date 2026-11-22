pragma ComponentBehavior: Bound
import QtQuick

FocusScope {
    id: fileBrowser

    property string mode: "open"
    property string filter: "all"
    property string folder: ""
    property bool multiple: false
    property var asker: ({})
    property alias chosen: choice.chosen
    property string order: "name"
    property bool hiddenShown: false
    property bool previewShown: true
    property real columnWidth: Tokens.pickerColumn
    default property alias footer: footerHolder.data
    readonly property string view: chosenView !== "" ? chosenView : place.data.view ?? "list"
    readonly property list<var> chosenFiles: choice.chosenRows
    readonly property FileLook looked: FileLook {
        file: quickLookItem.showing ? quickLookItem.file : fileBrowser.chosenFiles.length === 1 ? fileBrowser.chosenFiles[0] : null
        wanted: quickLookItem.showing || fileBrowser.previewShown
    }
    readonly property bool pickable: chosen.length > 0 && chosenFiles.every(row => row.matches)
    readonly property bool searching: query !== ""
    readonly property RowModel rows: searching ? found.rows : folder === "" ? recent.rows : listing.rows
    readonly property int rowCount: rows?.count ?? 0
    readonly property int fileCount: rowCount > 0 && rows.get(rowCount - 1).id === "" ? rowCount - 1 : rowCount
    readonly property string endNote: fileCount === rowCount ? ""
                                      : rows.get(fileCount).capped ? "The search stopped early. Type more of the name to find fewer files."
                                      : "Some drives were too slow to list"
    readonly property var placeState: place.data
    readonly property var sections: places.data.sections ?? []
    readonly property var allPlaces: sections.reduce((all, section) => all.concat(Array.from(section.places)), [])
    readonly property list<string> pinned: sections.filter(section => section.title === "Pinned")
                                                   .reduce((paths, section) => paths.concat(section.places.map(entry => entry.path)), [])
    readonly property string searchRoot: folder !== "" ? folder
                                         : allPlaces.find(entry => entry.glyph === "home")?.path ?? "/"
    readonly property bool canChange: folder !== "" && (place.data.writable ?? false)
    readonly property FileMenu fileMenu: fileMenuItem
    readonly property Menu menu: fileMenuItem.menu
    readonly property string emptyText: {
        const failure = { missing: "This folder isn't there any more", denied: "You can't open this folder",
                          failed: "This folder couldn't be read" }[place.data.error ?? ""]
        if (failure)
            return failure
        if (searching)
            return found.ready ? "Nothing here matches that name" : ""
        if (folder === "")
            return recent.ready ? "No recent files" : ""
        return listing.ready && !(place.data.loading ?? false) ? "This folder is empty" : ""
    }
    signal activated(string path)
    signal trashed(string undo, int count)
    signal askedToDelete(list<string> paths)

    property string chosenView: ""
    property string query: ""
    property alias cursor: choice.cursor
    property string renaming: ""
    property string notice: ""
    readonly property string placesMode: mode === "folder" ? "folder" : mode.startsWith("save") ? "save" : "open"

    function goTo(path: string): void {
        if (path === folder)
            return
        folder = path
        chosenView = view === "columns" ? view : ""
        clearSearch()
        choice.clear()
        notice = ""
        content.forceActiveFocus()
    }
    function jump(startText: string): void { pathJump.show(startText) }
    function goUp(): void {
        const crumbs = place.data.crumbs ?? []
        if (crumbs.length > 1)
            goTo(crumbs[crumbs.length - 2].path)
    }
    function setView(next: string): void {
        chosenView = next
        if (folder !== "")
            Core.send("files.view", { path: folder, view: next })
    }
    function setOrder(next: string): void {
        order = next
        Core.send("files.order", { order: next })
    }
    function showHidden(shown: bool): void {
        hiddenShown = shown
        Core.send("files.hidden", { shown: shown })
    }
    function jumpToSearch(): void { pathBar.focusSearch() }
    function clearSearch(): void {
        query = ""
        pathBar.clearSearch()
    }

    function rowAt(index: int): var { return index >= 0 && index < fileCount ? rows.get(index) : null }
    function rowId(path: string): string { return choice.idOf(path) }
    function isChosen(path: string): bool { return chosen.indexOf(path) >= 0 }
    function choose(index: int, modifiers: int): void { choice.choose(index, modifiers) }
    function chooseFile(row: var): void { choice.chooseRow(row) }
    function toggle(index: int): void { choice.toggle(index) }
    function rangeOf(from: int, to: int): list<string> { return choice.range(from, to) }
    function open(index: int): void {
        const row = rowAt(index)
        if (!row)
            return
        if (row.kind === "folder")
            goTo(row.path)
        else if (row.matches)
            activated(row.path)
    }
    function step(by: int, modifiers: int): void {
        const next = choice.step(by, modifiers)
        if (next >= 0)
            content.reveal(next)
    }
    function typeAhead(letter: string): void {
        const found = choice.typeAhead(letter)
        if (found >= 0)
            content.reveal(found)
    }

    function run(verb: string, args: var, then: var): void {
        notice = ""
        Core.call(verb, args, (ok, reply) => {
            if (!ok) {
                fileBrowser.notice = reply.msg ?? reply.code ?? ""
                return
            }
            if (then)
                then(reply)
        })
    }
    function newFolder(): void {
        if (!canChange)
            return
        run("files.mkdir", { folder: folder }, reply => {
            fileBrowser.chosen = [reply.path]
            fileBrowser.renaming = reply.path
        })
    }
    function startRename(): void {
        if (chosen.length === 1 && searching === false && folder !== "")
            renaming = chosen[0]
    }
    function rename(path: string, name: string): void {
        renaming = ""
        run("files.rename", { path: path, name: name }, reply => fileBrowser.chosen = [reply.path])
    }
    function trashChosen(): void {
        if (chosen.length === 0)
            return
        run("files.trash", { paths: chosen }, reply => {
            fileBrowser.chosen = []
            fileBrowser.trashed(reply.undo, reply.count)
        })
    }
    function quickLook(): void {
        const file = chosenFiles.find(row => row.kind !== "folder")
        if (file)
            quickLookItem.show(file, content.itemAt(rows.indexOf(rowId(file.path))))
    }
    function pin(path: string): void { run("files.pin", { path: path }, null) }
    function unpin(path: string): void { run("files.unpin", { path: path }, null) }

    Topic { id: places; name: `files.places/${fileBrowser.placesMode}` }
    Topic { id: place; name: fileBrowser.folder !== "" ? `files.place/${Core.segment(fileBrowser.folder)}` : "" }
    Topic { id: listing; name: fileBrowser.folder !== "" && !fileBrowser.searching ? fileBrowser.folderTopic(fileBrowser.folder) : "" }
    Topic { id: recent; name: fileBrowser.folder === "" && !fileBrowser.searching ? `files.recent/${fileBrowser.filter}` : "" }
    Topic { id: found; name: fileBrowser.searching ? `files.search/${fileBrowser.filter}/${Core.segment(fileBrowser.searchRoot)}/${Core.segment(fileBrowser.query)}` : "" }

    function folderTopic(path: string): string {
        return `files.folder/${order}/${hiddenShown ? "shown" : "hidden"}/${filter}/${Core.segment(path)}`
    }

    RowChoice {
        id: choice
        rows: fileBrowser.rows
        count: fileBrowser.fileCount
        multiple: fileBrowser.multiple
        keyedByPath: fileBrowser.folder === "" || fileBrowser.searching
        typeAheadMs: Tokens.pickerTypeAheadMs
    }

    FileKeys { id: fileKeys; browser: fileBrowser }

    Row {
        anchors.fill: parent

        PlacesSide {
            id: side
            browser: fileBrowser
            sections: fileBrowser.sections
            width: Tokens.pickerSide
            height: parent.height
        }
        Hairline { vertical: true; height: parent.height }

        Column {
            id: main
            width: fileBrowser.width - side.width - 1
            height: parent.height

            PathBar {
                id: pathBar
                browser: fileBrowser
                width: main.width
                onSearched: text => fileBrowser.query = text
            }
            BrowserBody {
                id: content
                browser: fileBrowser
                keys: fileKeys
                width: main.width
                height: main.height - pathBar.height - noticeLine.height - footerHolder.height
                focus: true
            }
            Footer {
                id: noticeLine
                visible: fileBrowser.notice !== ""
                height: visible ? implicitHeight : 0
                tone: "danger"
                text: fileBrowser.notice
            }
            Item {
                id: footerHolder
                width: main.width
                height: childrenRect.height
            }
        }
    }

    PathJump { id: pathJump; browser: fileBrowser; anchors.fill: parent }
    FileMenu { id: fileMenuItem; browser: fileBrowser }
    QuickLook { id: quickLookItem; looked: fileBrowser.looked }
}
