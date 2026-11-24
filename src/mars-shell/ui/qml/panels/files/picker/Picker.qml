pragma ComponentBehavior: Bound
import QtQuick

AppWindow {
    id: picker

    readonly property string mappedTitle: "File Picker"
    property var request: ({})
    readonly property bool isOpen: shown
    readonly property string mode: request.mode ?? "open"
    readonly property bool saving: mode === "save"
    readonly property bool choosingFolder: mode === "folder" || mode === "save_many"
    property bool grown: true
    property bool folding: false
    property bool titled: false
    readonly property var filters: request.filters ?? []
    property int filterIndex: 0
    readonly property var room: Tokens.shadowRoom
    readonly property real browserWidth: width - 2 * room[0]
    readonly property real browserHeight: height - room[1] - room[2]
    readonly property SaveBox saveBox: saveLoader.item as SaveBox
    readonly property bool answered: prompts.ready && request.id !== undefined && !prompts.list.some(row => row.id === picker.request.id)
    readonly property string acceptWord: request.accept ?? ""
    readonly property list<string> choice: chosenPaths()
    readonly property bool acceptable: saving ? (saveBox?.savable ?? false)
                                     : choosingFolder ? choice.length === 1 && choice[0] !== "" && (fileBrowser.chosen.length === 0 || fileBrowser.pickable)
                                     : fileBrowser.pickable
    readonly property string acceptText: {
        if (saving)
            return saveBox?.replaces ? "Replace" : acceptWord
        if (choosingFolder)
            return choice[0] ? `${acceptWord} “${Format.baseName(choice[0])}”` : acceptWord
        return fileBrowser.chosen.length > 1 ? `${acceptWord} ${fileBrowser.chosen.length} files` : acceptWord
    }
    signal gone()

    name: "picker"
    title: mappedTitle
    cardOnly: true
    onShownChanged: {
        if (shown)
            return
        if (!answered)
            cancel()
        gone()
    }
    onAnsweredChanged: if (answered && shown) close()
    onActiveChanged: {
        if (!active || titled)
            return
        titled = true
        title = request.title || mappedTitle
    }

    FocusAway {
        watching: picker.shown
        onLeft: picker.cancel()
    }

    function open(a: var): void {
        if (shown) {
            raise()
            return
        }
        request = a[0]
        grown = !saving
        filterIndex = request.filter ?? 0
        fitToFocusedOutput(Qt.size(request.width ?? 0, request.height ?? 0), Tokens.pickerMin, Tokens.pickerMostOfOutput,
                           Qt.size(2 * room[0], room[1] + room[2]))
        shown = true
        Shell.setShown(name, true)
    }
    function fold(wanted: bool): void {
        if (wanted === grown)
            return
        folding = true
        grown = wanted
        folding = card.resizing
    }
    function chosenPaths(): list<string> {
        if (saving)
            return saveBox ? [saveBox.path] : []
        if (!choosingFolder)
            return fileBrowser.chosen
        const rows = fileBrowser.chosenFiles
        return [rows.length === 1 && rows[0].kind === "folder" ? rows[0].path : fileBrowser.folder]
    }
    function endedIn(): var {
        const folder = saving && saveBox ? saveBox.folder : fileBrowser.folder
        const ending = { id: request.id, width: browserWidth, height: browserHeight }
        if (folder !== "")
            ending.folder = folder
        return ending
    }
    function answer(paths: list<string>): void {
        const reply = Object.assign(endedIn(), { paths: paths })
        if (filters.length > 0)
            reply.filter = filterIndex
        if (saving)
            Core.call("prompt.answer", reply, (ok, refusal) => {
                if (!ok && picker.saveBox)
                    picker.saveBox.refusal = refusal.msg ?? refusal.code ?? ""
            })
        else
            fileBrowser.run("prompt.answer", reply, null)
    }
    function accept(): void {
        if (acceptable)
            answer(choice)
    }
    function cancel(): void { Core.call("prompt.cancel", endedIn(), Core.logged("picker: cancel")) }
    function stepBack(): void {
        if (pickerFooter.confirming)
            pickerFooter.deleting = []
        else
            cancel()
    }
    function chooseActivated(path: string): void {
        if (saving)
            return
        answer(fileBrowser.multiple && fileBrowser.pickable && fileBrowser.chosen.indexOf(path) >= 0 ? fileBrowser.chosen : [path])
    }
    function takeDrop(drop: var): void {
        if (drop.source?.browser === fileBrowser)
            return
        const paths = drop.urls.map(url => Shell.localPath(url)).filter(path => path !== "")
        if (paths.length > 0)
            answer(fileBrowser.multiple ? paths : paths.slice(0, 1))
    }

    Topic { id: prompts; name: "prompts" }

    Glass {
        id: card
        x: (picker.width - width) / 2
        y: picker.room[1]
        width: picker.grown ? picker.browserWidth : Tokens.pickerSaveBox
        height: picker.grown ? picker.browserHeight : (picker.saveBox?.compactHeight ?? 0) + pickerFooter.height + 2 * hairline
        fitsContent: picker.folding
        onSettled: picker.folding = false
        holdAt: Qt.point(0.5, 0)
        fitFeel: picker.grown ? Tokens.springy(Feels.fit) : Feels.leave

        FocusScope {
            id: content
            x: (card.width - picker.browserWidth) / 2
            width: picker.browserWidth - 2 * card.hairline
            height: picker.browserHeight - 2 * card.hairline
            focus: true
            Keys.onEscapePressed: picker.stepBack()

            DragHandler {
                target: null
                onActiveChanged: if (active) picker.window.startSystemMove()
            }
            DropArea {
                anchors.fill: parent
                enabled: picker.mode === "open"
                onDropped: drop => picker.takeDrop(drop)
            }

            Loader {
                id: saveLoader
                active: picker.saving
                x: (content.width - Tokens.pickerSaveColumn) / 2
                width: Tokens.pickerSaveColumn
                focus: picker.saving
                sourceComponent: SaveBox {
                    request: picker.request
                    browser: fileBrowser
                    grown: picker.grown
                    onGrownWanted: wanted => picker.fold(wanted)
                    onSubmitted: picker.accept()
                    Component.onCompleted: focusName()
                }
            }

            Fade {
                id: shownBrowser
                current: picker.grown
                y: picker.saving ? (picker.saveBox?.headHeight ?? 0) : 0
                width: content.width
                height: content.height - y - pickerFooter.height

                FileBrowser {
                    id: fileBrowser
                    anchors.fill: parent
                    focus: !picker.saving
                    mode: picker.mode
                    filter: picker.filters.length > 0 ? `${picker.request.id}.${picker.filterIndex}` : picker.choosingFolder ? "folders" : "all"
                    folder: picker.request.folder ?? ""
                    multiple: picker.request.multiple ?? false
                    lifts: true
                    asker: picker.saving ? ({}) : { name: picker.request.app?.name ?? "", icon: picker.request.app?.icon ?? "", title: picker.request.title ?? "" }
                    order: picker.request.order ?? "name"
                    hiddenShown: picker.request.hidden ?? false
                    onActivated: path => picker.chooseActivated(path)
                    onTrashed: (undo, count) => toast.show(undo, count)
                    onAskedToDelete: paths => pickerFooter.askDelete(paths)
                }
                TrashToast {
                    id: toast
                    browser: fileBrowser
                    anchors.horizontalCenter: parent.horizontalCenter
                    anchors.bottom: parent.bottom
                    anchors.bottomMargin: Tokens.pad
                }
            }

            PickerFooter {
                id: pickerFooter
                browser: fileBrowser
                acceptText: picker.acceptText
                acceptable: picker.acceptable
                filters: picker.filters
                filterIndex: picker.filterIndex
                width: card.shownWidth - 2 * card.hairline
                x: (content.width - width) / 2
                y: card.shownHeight - 2 * card.hairline - height
                onAccepted: picker.accept()
                onCancelled: picker.cancel()
                onFilterChosen: index => picker.filterIndex = index
            }

            ResizeGrip {
                visible: picker.grown && !card.resizing
                x: content.width - width - Tokens.small
                y: content.height - height - Tokens.small
            }
        }
    }
}
