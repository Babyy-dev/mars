pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: fileMenu

    required property FileBrowser browser
    readonly property Menu menu: menuItem

    function choicesFor(file: var): list<var> {
        const custom = browser.menuChoices
        if (custom)
            return custom(file)
        if (!file)
            return browser.canChange ? [[["", "New folder", "", "", ["Ctrl", "Shift", "N"]], () => browser.newFolder()]] : []
        return opening(file).concat([null], changing(file), [null], removing())
    }
    function opening(file: var): list<var> {
        const folder = file.kind === "folder"
        const out = []
        if (folder)
            out.push([["", "Open", "", "", ["Ctrl", "↓"]], () => browser.goTo(file.path)])
        else if (file.matches)
            out.push([["", browser.placesMode === "save" ? "Replace this file" : "Choose", "", "", ["Enter"]], () => browser.activated(file.path)])
        if (!folder)
            out.push([["", "Preview", "", "", ["Space"]], () => browser.quickLook()])
        if (folder && browser.mode === "folder")
            out.push([`Choose “${file.name}”`, () => browser.activated(file.path)])
        return out
    }
    function changing(file: var): list<var> {
        const out = [[["", "Rename", "", "", ["F2"]], () => browser.startRename()]]
        if (file.kind === "folder" && browser.pinned.indexOf(file.path) >= 0)
            out.push(["Unpin from the sidebar", () => browser.unpin(file.path)])
        else if (file.kind === "folder")
            out.push(["Pin to the sidebar", () => browser.pin(file.path)])
        if (browser.canChange)
            out.push([["", "New folder", "", "", ["Ctrl", "Shift", "N"]], () => browser.newFolder()])
        return out
    }
    function removing(): list<var> {
        return [[["", "Move to the Trash", "", "", ["Delete"]], () => browser.trashChosen()],
                [["", "Delete for good…", "", "", ["Shift", "Delete"]], () => browser.askedToDelete(browser.chosen), "danger"]]
    }

    Menu { id: menuItem }
}
