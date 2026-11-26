pragma ComponentBehavior: Bound
import QtQuick

QtObject {
    id: menu

    required property FileBrowser browser
    required property ExplorerApp app
    required property string window
    required property ConfirmDialog confirm
    property bool previewOn: false
    property var handlers: ({})
    property var others: []
    readonly property var views: [{ name: "List", view: "list", keys: ["Ctrl", "1"] }, { name: "Grid", view: "grid", keys: ["Ctrl", "2"] },
                                  { name: "Columns", view: "columns", keys: ["Ctrl", "3"] }]
    readonly property bool inTrash: (browser.elsewhere?.topic ?? "").startsWith("trash.items/")
    readonly property var orders: [{ name: "Name", order: "name" }, { name: "Date modified", order: "modified-desc" }, { name: "Size", order: "size-desc" },
                                   { name: "Kind", order: "kind" }]
    signal trashStarted(string job)

    function hint(label: string, keys: list<string>): var { return ["", label, "", "", keys] }
    function marked(on: bool): string { return on ? "checked" : "unchecked" }
    function allowed(can: bool): string { return can ? "" : "disabled" }

    function choicesFor(file: var): list<var> {
        if (inTrash)
            return trashChoicesFor(file)
        if (browser.elsewhere)
            return file && file.kind !== "folder" ? [[hint("Preview", ["Space"]), () => browser.quickLook()]] : []
        if (browser.inArchive)
            return packedChoicesFor(file)
        if (!file)
            return [[hint("New folder", ["Ctrl", "Shift", "N"]), () => browser.newFolder()],
                    pasting(browser.folder),
                    [hint("Copy Path", ["Ctrl", "Shift", "C"]), () => copyPaths([]), allowed(browser.folder !== "")], null,
                    [hint("Show hidden files", ["Ctrl", "Shift", "."]), () => browser.showHidden(!browser.hiddenShown), marked(browser.hiddenShown)],
                    [hint("Properties", ["Alt", "Enter"]), () => openProperties([browser.folder])]]
        const files = browser.chosenFiles.length > 0 ? browser.chosenFiles : [file]
        const paths = files.map(row => row.path)
        const opening = [[hint("Open", ["Enter"]), () => open(files)]]
        if (canOpenInNewWindows(files))
            opening.push([hint("Open in New Window", ["Ctrl", "Enter"]), () => openInNewWindows(files)])
        if (paths.length === 1 && file.kind !== "folder") {
            ask(file)
            opening.push(["Open with", ["Open with", () => openWith(file)]])
        }
        const unpacking = files.every(row => row.browsable === true)
                          ? [null, ["Extract here", () => extract(paths, browser.folder), allowed(browser.canChange)], ["Extract to…", () => extractTo(paths)]]
                          : []
        const leaving = allowed(browser.folder === "" || browser.searching || browser.canChange)
        return opening.concat(unpacking, [null,
                               [hint("Cut", ["Ctrl", "X"]), () => cut(paths), leaving],
                               [hint("Copy", ["Ctrl", "C"]), () => copy(paths)],
                               [hint("Copy Path", ["Ctrl", "Shift", "C"]), () => copyPaths(paths)],
                               pasting(file.kind === "folder" && paths.length === 1 ? file.path : browser.folder), null,
                               [hint("Rename", ["F2"]), () => browser.startRename(), allowed(browser.canRename)],
                               [hint("Move to Trash", ["Delete"]), () => trash(paths), leaving], null,
                               [hint("Properties", ["Alt", "Enter"]), () => openProperties(paths)]])
    }
    function packedChoicesFor(file: var): list<var> {
        const hidden = [hint("Show hidden files", ["Ctrl", "Shift", "."]), () => browser.showHidden(!browser.hiddenShown), marked(browser.hiddenShown)]
        const editing = browser.archiveWritable
        if (!file)
            return [["Extract all to…", () => extractTo([browser.archive.path])], null]
                   .concat(editing ? [[hint("New folder", ["Ctrl", "Shift", "N"]), () => browser.newFolder()], pasting(browser.folder), null] : [], [hidden])
        const files = browser.chosenFiles.length > 0 ? browser.chosenFiles : [file]
        const paths = files.map(row => row.path)
        const opening = [[hint("Open", ["Enter"]), () => open(files)]]
        if (paths.length === 1 && file.kind !== "folder") {
            ask(file)
            opening.push(["Open with", ["Open with", () => openWith(file)]])
        }
        const changing = editing ? [null,
                                    [hint("Rename", ["F2"]), () => browser.startRename(), allowed(browser.canRename)],
                                    [hint("Move to Trash", ["Delete"]), () => trash(paths)]] : []
        return opening.concat([null,
                               [hint("Copy", ["Ctrl", "C"]), () => copy(paths)],
                               ["Extract to…", () => extractTo(paths)]], changing)
    }
    function trashChoicesFor(file: var): list<var> {
        if (!file)
            return [["Empty Trash…", () => askToEmpty(), browser.fileCount > 0 ? "" : "disabled"]]
        const files = browser.chosenFiles.length > 0 ? browser.chosenFiles : [file]
        const previewing = files.length === 1 && file.kind !== "folder" ? [[hint("Preview", ["Space"]), () => browser.quickLook()]] : []
        return [["Restore", () => restore(files)]].concat(previewing, [null,
                [hint("Delete forever", ["Shift", "Delete"]), () => askToDeleteForever(files), "danger"], null,
                [hint("Properties", ["Alt", "Enter"]), () => openProperties(files.map(row => row.path))]])
    }
    function moreChoices(): list<var> {
        const view = browser.view
        const shown = views.filter(entry => entry.view !== "columns" || browser.folder !== "")
                           .map(entry => [hint(entry.name, entry.keys), () => browser.setView(entry.view), view === entry.view ? "current" : ""])
        const sorts = orders.map(entry => [entry.name, () => browser.setOrder(entry.order), browser.order === entry.order ? "current" : ""])
        return shown.concat([null], sorts, [null,
                            [hint("Show hidden files", ["Ctrl", "Shift", "."]), () => browser.showHidden(!browser.hiddenShown), marked(browser.hiddenShown)],
                            [hint("Preview pane", ["Ctrl", "P"]), () => previewOn = !previewOn, browser.inColumns ? "disabled" : marked(previewOn)]])
    }

    function ask(file: var): void {
        handlers = ({ mime: file.mime })
        Core.call("handlers.list", { mime: file.mime }, (ok, reply) => {
            if (ok && menu.handlers.mime === file.mime)
                menu.handlers = reply
        })
        Core.call("handlers.all", {}, (ok, reply) => {
            if (ok)
                menu.others = reply.apps
        })
    }
    function openWith(file: var): list<var> {
        const offered = [handlers.default].concat(handlers.recommended ?? [], handlers.related ?? [])
                                          .filter((app, at, all) => app && all.findIndex(other => other?.id === app.id) === at)
        const opener = entry => [["", entry.name, entry.id === handlers.default?.id ? "Default" : "", "", []], () => openIn([file.path], entry.id, false)]
        const others = menu.others.filter(entry => !offered.some(known => known.id === entry.id))
        const defaults = () => offered.concat(others).map(entry => [entry.name, () => setDefault(entry.id), entry.id === handlers.default?.id ? "current" : ""])
        return offered.map(opener).concat([null,
                                           ["Other app…", ["Other app", () => others.map(entry => [entry.name, () => openIn([file.path], entry.id, true)])]],
                                           ["Set as default…", ["Always open with", defaults]]])
    }
    function open(files: list<var>): void {
        const opened = files.filter(row => row.kind !== "folder").map(row => row.path)
        if (files.length === 1 && browser.opensAsFolder(files[0]))
            browser.goTo(files[0].path)
        else if (opened.length > 0)
            browser.unpacked(opened, paths => browser.run("handlers.open", { paths: paths }, null))
    }
    function openIn(paths: list<string>, app: string, remember: bool): void {
        browser.unpacked(paths, local => browser.run("handlers.open", { paths: local, app: app, remember: remember }, null))
    }
    function extract(paths: list<string>, into: string): void {
        const jobs = browser.inArchive ? [paths] : paths.map(path => [path])
        for (const sources of jobs)
            browser.run("fileops.extract", { sources: sources, into: into, window: window }, null)
    }
    function extractTo(paths: list<string>): void {
        const archive = browser.archive?.path ?? ""
        const start = archive !== "" ? Shell.parentPath(archive) : browser.folder
        Core.call("files.pick", { mode: "folder", app: { name: "Files" }, title: "Extract to", accept: "Extract", folder: start }, (ok, reply) => {
            if (ok && reply.paths.length > 0)
                menu.extract(paths, reply.paths[0])
            else if (!ok && reply.code !== "canceled")
                menu.browser.notice = Format.failure(reply)
        })
    }
    function setDefault(app: string): void {
        browser.run("handlers.set_default", { mime: handlers.mime, app: app }, () => menu.handlers = Object.assign({}, menu.handlers, { default: { id: app } }))
    }

    function copy(paths: list<string>): void { offer(paths, false) }
    function copyPaths(paths: list<string>): void {
        const copied = paths.length > 0 ? paths : [browser.folder].filter(folder => folder !== "")
        if (!inTrash && !browser.inArchive && copied.length > 0)
            app.copyPaths(copied)
    }
    function canOpenInNewWindows(files: list<var>): bool {
        return files.length > 0 && files.every(row => browser.opensInNewWindow(row))
    }
    function openInNewWindows(files: list<var>): void {
        if (canOpenInNewWindows(files))
            app.openFolders(files.map(row => row.path))
    }
    function cut(paths: list<string>): void { offer(paths, true) }
    function offer(paths: list<string>, cut: bool): void {
        if (paths.length === 0 || (cut && browser.inArchive))
            return
        const row = paths.length === 1 ? browser.chosenFiles.find(file => file.path === paths[0]) : null
        const image = !cut && row?.image && !browser.inArchive ? row.path : ""
        browser.run("fileops.clip", { paths: paths, cut: cut }, reply => Shell.offerFiles(reply.types, image))
    }
    function pasting(into: string): var {
        return [hint("Paste", ["Ctrl", "V"]), () => paste(into), allowed(browser.canChange && Object.keys(Shell.clipboardFiles()).length > 0)]
    }
    function paste(into: string): void {
        const offered = Shell.clipboardFiles()
        if (into === "" || Object.keys(offered).length === 0)
            return
        browser.run("fileops.clipped", { types: offered }, clipped => {
            if (clipped.paths.length === 0)
                return
            browser.run(clipped.cut ? "fileops.move" : "fileops.copy", { sources: clipped.paths, into: into, window: window }, started => {
                if (clipped.cut)
                    menu.app.cuts.clearAfter(started.job, offered)
            })
        })
    }
    function removable(paths: list<string>): bool {
        return paths.length > 0 && !browser.elsewhere && (!browser.inArchive || browser.archiveWritable)
    }
    function trash(paths: list<string>): void {
        if (removable(paths))
            browser.run("fileops.trash", { paths: paths, window: window }, started => {
                browser.chosen = []
                menu.trashStarted(started.job)
            })
    }
    function openProperties(paths: list<string>): void {
        if (browser.inArchive)
            return
        const rows = paths.map(path => browser.chosenFiles.find(row => row.path === path) ?? { path: path, kind: path === browser.folder ? "folder" : "" })
        menu.app.openProperties(paths, rows, window)
    }
    function trashed(files: list<var>): list<var> {
        return files.map(row => ({ trash: row.trash, trash_name: row.trash_name, device: row.device, inode: row.inode, born: row.born }))
    }
    function restore(files: list<var>): void {
        if (inTrash && files.length > 0)
            browser.run("fileops.restore", { items: trashed(files), window: window }, () => browser.chosen = [])
    }
    function askToDeleteForever(files: list<var>): void {
        const paths = files.map(row => row.path)
        if (inTrash ? files.length === 0 : !removable(paths))
            return
        const named = files.length === 1 ? `“${files[0].name}”` : Format.count(files.length, "item", "items")
        const [verb, args] = inTrash ? ["fileops.purge", { items: trashed(files), window: window }]
                                     : ["fileops.delete", { paths: paths, window: window }]
        confirm.askBeforeDestroying(`Delete ${named} forever?`, "This can't be undone.", "Delete Forever",
                    () => browser.run(verb, args, () => menu.browser.chosen = []))
    }
    function askToEmpty(): void {
        const count = browser.fileCount
        if (count === 0)
            return
        confirm.askBeforeDestroying("Empty the Trash?", `${Format.count(count, "item", "items")} will be deleted forever. This can't be undone.`, "Empty Trash",
                    () => browser.run("fileops.purge", { all: true, window: menu.window }, () => menu.browser.chosen = []))
    }
}
