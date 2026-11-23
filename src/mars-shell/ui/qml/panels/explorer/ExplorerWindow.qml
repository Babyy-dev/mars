pragma ComponentBehavior: Bound
import QtQuick

AppWindow {
    id: explorerWindow

    required property int key
    required property ExplorerApp app
    readonly property string token: `files-${key}`
    readonly property string askedFolder: app.asked[key]?.folder ?? ""
    readonly property var crumbs: fileBrowser.placeState.crumbs ?? []
    readonly property var drives: drivesTopic.list
    property Item dropOver: null
    property string dropAction: ""

    function status(): string {
        const count = fileBrowser.fileCount
        const items = count === 1 ? "1 item" : `${count} items`
        const chosen = fileBrowser.chosenFiles
        const size = chosen.reduce((sum, row) => sum + (row.size ?? 0), 0)
        const base = chosen.length > 0 ? `${chosen.length} of ${count} selected${size > 0 ? ", " + Format.bytes(size) : ""}` : items
        const drive = drops.driveOf(fileBrowser.folder)
        const free = drive !== "" ? explorerWindow.drives.find(row => row.path === drive)?.free ?? null : null
        return free !== null && !fileBrowser.elsewhere ? `${base} · ${Format.bytes(free)} free` : base
    }
    function hovered(into: string, drag: var, over: Item): void {
        dropOver = over
        dropAction = drops.actionFor(drag, into)
        badge.at = over.mapToItem(fileBrowser, drag.x, drag.y)
    }

    name: token
    title: fileBrowser.elsewhere ? fileBrowser.elsewhere.name : crumbs.length > 0 ? crumbs[crumbs.length - 1].name : "Files"
    implicitWidth: Tokens.explorerWidth
    implicitHeight: Tokens.explorerHeight
    shown: true
    onClosed: Qt.callLater(explorerWindow.app.closed, key)
    Component.onCompleted: {
        if (askedFolder === "trash:")
            fileBrowser.goElsewhere(trashPlace.place)
    }

    Topic { id: drivesTopic; name: "drives.list/all" }
    Topic { id: summaryTopic; name: "fileops.summary" }
    JobDetails {
        id: jobDetails
        menu: fileBrowser.menu
        destinations: fileBrowser.arrivals
    }
    FileDrops {
        id: drops
        drives: explorerWindow.drives
        packedIn: fileBrowser.archiveWritable ? fileBrowser.archive.path : ""
        onFailed: message => fileBrowser.notice = message
    }
    ExplorerMenu {
        id: choices
        browser: fileBrowser
        app: explorerWindow.app
        window: explorerWindow.token
        confirm: confirmDialog
    }

    ExplorerUndo {
        id: undoing
        browser: fileBrowser
        confirm: confirmDialog
        window: explorerWindow.token
    }

    FileBrowser {
        id: fileBrowser
        newFolderVerb: "fileops.new_folder"
        entersArchives: true
        windowTag: explorerWindow.token
        anchors.fill: parent
        focus: true
        multiple: true
        carries: true
        justNowShown: false
        previewShown: choices.previewOn
        folder: explorerWindow.askedFolder === "trash:" ? "" : explorerWindow.askedFolder
        chosen: explorerWindow.app.asked[explorerWindow.key]?.chosen ?? []
        menuChoices: file => choices.choicesFor(file)
        moreChoices: () => choices.moreChoices()
        arrivals: summaryTopic.data.destinations ?? []
        side.skipped: ["devices"]
        side.tail: [
            ExplorerDrives {
                width: fileBrowser.side.width - 2 * Tokens.pad
                browser: fileBrowser
                rows: explorerWindow.drives
            }
        ]
        side.foot: [TrashPlace { id: trashPlace; browser: fileBrowser }]

        function went(): void {
            if (folder !== "")
                Core.send("explorer.went", { folder: folder })
        }
        onFolderChanged: went()
        Component.onCompleted: went()
        onAskedToDelete: choices.askToPurge(chosenFiles)
        onActivated: path => choices.open(chosenFiles.length > 0 ? chosenFiles : [rowAt(rows.indexOf(rowId(path)))])
        onProgressAsked: (from, job, place) => jobDetails.show(from, job, place)
        onDropHovered: (into, drag, over) => explorerWindow.hovered(into, drag, over)
        onDropLeft: over => {
            if (explorerWindow.dropOver === over)
                explorerWindow.dropAction = ""
        }
        onDroppedOn: (into, drop) => {
            explorerWindow.dropAction = ""
            drops.drop(drop, into, explorerWindow.token)
        }

        Column {
            width: parent.width
            Hairline { width: parent.width }
            Item {
                width: parent.width
                height: Math.max(statusLine.implicitHeight, trashActions.height)
                Footer {
                    id: statusLine
                    width: parent.width - 2 * statusLine.inset - (trashActions.visible ? trashActions.width : 0)
                    anchors.verticalCenter: parent.verticalCenter
                    bottomPadding: Tokens.small
                    topPadding: Tokens.small
                    wrapMode: Text.NoWrap
                    elide: Text.ElideRight
                    text: explorerWindow.status()
                }
                Row {
                    id: trashActions
                    visible: choices.inTrash
                    anchors.right: parent.right
                    anchors.rightMargin: statusLine.inset
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Tokens.controlGap
                    Button {
                        visible: fileBrowser.chosenFiles.length > 0
                        text: "Restore"
                        onClicked: choices.restore(fileBrowser.chosenFiles)
                    }
                    Button {
                        visible: fileBrowser.fileCount > 0
                        text: "Empty Trash…"
                        onClicked: choices.askToEmpty()
                    }
                }
            }
        }
    }

    TextZoomKeys {}

    ConfirmDialog { id: confirmDialog }

    ClashQuestion {
        window: explorerWindow.token
        browser: fileBrowser
    }

    PasswordQuestion {
        window: explorerWindow.token
        browser: fileBrowser
    }

    DragBadge {
        id: badge
        shown: explorerWindow.dropAction !== ""
        glyph: explorerWindow.dropAction === "copy" ? Tokens.glyphCopy : explorerWindow.dropAction === "trash" ? Tokens.glyphDelete : Tokens.glyphMoveFile
        word: explorerWindow.dropAction === "copy" ? "Copy" : explorerWindow.dropAction === "trash" ? "Move to Trash" : "Move"
    }

    Shortcut { sequence: "Ctrl+P"; onActivated: choices.previewOn = !choices.previewOn }
    Shortcut { sequences: ["Alt+Return", "Alt+Enter"]; onActivated: choices.openProperties(fileBrowser.chosen) }
    Shortcut { sequences: [StandardKey.Copy]; onActivated: choices.copy(fileBrowser.chosen) }
    Shortcut { sequences: [StandardKey.Cut]; onActivated: choices.cut(fileBrowser.chosen) }
    Shortcut { sequences: [StandardKey.Paste]; onActivated: choices.paste(fileBrowser.canChange ? fileBrowser.folder : "") }
    Shortcut { sequences: [StandardKey.Undo]; onActivated: undoing.undo() }
    Shortcut { sequences: [StandardKey.Delete]; onActivated: choices.trash(fileBrowser.chosen) }
}
