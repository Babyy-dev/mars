pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: box

    required property var request
    required property FileBrowser browser
    required property bool grown
    signal grownWanted(bool grown)
    signal submitted()

    property string saveFolder: request.folder ?? ""
    property var check: ({})
    property bool checkCurrent: false
    property bool submitWanted: false
    property string refusal: ""
    readonly property string folder: grown && browser.folder !== "" ? browser.folder : saveFolder
    readonly property string name: field.text.trim()
    readonly property bool replaces: (check.exists ?? false) && !(check.is_folder ?? false)
    readonly property bool savable: name !== "" && !check.problem && !(check.is_folder ?? false)
    readonly property var places: browser.allPlaces
    readonly property var home: places.find(place => place.home) ?? null
    readonly property real headHeight: column.height + Tokens.pad
    readonly property real compactHeight: folderRow.y + folderRow.height + Tokens.pad
    readonly property string extensionNote: {
        const change = check.extension
        if (!change || change.was === "")
            return ""
        return change.now !== "" ? `Saves as .${change.now} instead of .${change.was}` : `Saves without .${change.was} at the end`
    }
    readonly property string folderNote: {
        const problems = { slash: "A name can't have a / in it", dot: "A name can't be . or ..", too_long: "That name is too long" }
        if (refusal !== "")
            return refusal
        if (check.problem && problems[check.problem])
            return problems[check.problem]
        if (check.is_folder)
            return `There's a folder called “${name}” in ${browser.placeName(folder)}`
        return replaces ? `“${name}” is already in ${browser.placeName(folder)}` : ""
    }

    implicitWidth: Tokens.pickerSaveColumn
    implicitHeight: compactHeight

    function keepExtension(): void {
        const change = check.extension
        const stem = change.now !== "" ? name.slice(0, name.length - change.now.length - 1) : name
        field.setText(`${stem}.${change.was}`)
    }
    function recheck(): void {
        refusal = ""
        checkCurrent = false
        submitWanted = false
        if (folder === "")
            return
        const asked = { folder: folder, name: name, original: request.name ?? "" }
        Core.call("files.check_name", asked, (ok, reply) => {
            if (asked.name !== box.name || asked.folder !== box.folder)
                return
            box.check = ok ? reply : ({})
            box.checkCurrent = true
            if (box.submitWanted)
                box.submit()
        })
    }
    function submit(): void {
        submitWanted = !checkCurrent
        if (checkCurrent && savable)
            submitted()
    }
    function folderChoices(): list<var> {
        const choice = place => [place.name, () => box.saveFolder = place.path].concat(place.path === saveFolder ? ["current"] : [])
        const out = []
        for (const section of browser.sections.filter(section => ["recent", "pinned"].indexOf(section.kind) >= 0 && section.places.length > 0))
            out.push([section.title, null, "disabled"], ...section.places.map(choice), null)
        if (home)
            out.push(choice(home))
        out.push(["Another folder…", () => box.grownWanted(true)])
        return out
    }
    function focusName(): void { field.focusField() }

    onNameChanged: recheck()
    onFolderChanged: recheck()
    onGrownChanged: {
        if (grown)
            browser.goTo(saveFolder)
        else if (browser.folder !== "")
            saveFolder = browser.folder
    }
    Component.onCompleted: {
        field.setText(request.name ?? "")
        recheck()
    }

    Connections {
        target: box.browser
        function onChosenChanged(): void {
            const file = box.browser.chosenFiles.find(row => row.kind !== "folder")
            if (box.browser.chosen.length === 1 && file)
                field.setText(file.name)
        }
        function onActivated(path: string): void {
            field.setText(Format.baseName(path))
            box.submit()
        }
    }

    Column {
        id: column
        width: box.width
        topPadding: Tokens.pad
        spacing: Tokens.fieldGap

        AskingAppLine {
            name: box.request.app?.name ?? ""
            icon: box.request.app?.icon ?? ""
            title: box.request.title ?? ""
        }
        Row {
            spacing: Tokens.controlGap
            Txt {
                width: Tokens.pickerSaveLabel
                height: field.height
                horizontalAlignment: Text.AlignRight
                verticalAlignment: Text.AlignVCenter
                role: "sub"
                text: "Name"
            }
            Field {
                id: field
                width: box.width - Tokens.pickerSaveLabel - grow.width - 2 * Tokens.controlGap
                onFocusedChanged: if (focused) Qt.callLater(field.selectStem)
                onAccepted: box.submit()
            }
            GlyphButton {
                id: grow
                anchors.verticalCenter: field.verticalCenter
                glyph: box.grown ? Tokens.glyphUp : Tokens.glyphDown
                tip: box.grown ? "Back to the small box" : "Show every folder"
                onClicked: box.grownWanted(!box.grown)
            }
        }
        ActionLine {
            visible: box.extensionNote !== ""
            x: Tokens.pickerSaveLabel + Tokens.controlGap
            width: box.width - x
            text: box.extensionNote
            action: box.extensionNote !== "" ? `Keep .${box.check.extension.was}` : ""
            onActed: box.keepExtension()
        }
        Txt {
            visible: box.folderNote !== ""
            x: Tokens.pickerSaveLabel + Tokens.controlGap
            width: box.width - x
            wrapMode: Text.Wrap
            role: box.replaces && box.refusal === "" ? "sub" : "danger"
            text: box.folderNote
        }
    }

    Fade {
        id: folderRow
        current: !box.grown
        y: column.height
        width: box.width
        height: folderButton.height

        Txt {
            width: Tokens.pickerSaveLabel
            height: folderButton.height
            horizontalAlignment: Text.AlignRight
            verticalAlignment: Text.AlignVCenter
            role: "sub"
            text: "Folder"
        }
        Button {
            id: folderButton
            x: Tokens.pickerSaveLabel + Tokens.controlGap
            glyph: Tokens.glyphFolder
            text: box.browser.placeName(box.saveFolder)
            onClicked: box.browser.menu.under(folderButton, box.folderChoices(), "")
        }
    }
}
