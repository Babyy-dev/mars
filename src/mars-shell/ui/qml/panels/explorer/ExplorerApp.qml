pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: explorer

    property int nextKey: 0
    property var asked: ({})
    property var inspecting: ({})
    readonly property ClipboardCuts cuts: ClipboardCuts {}

    function parentOf(path: string): string {
        const cut = path.lastIndexOf("/")
        return cut > 0 ? path.slice(0, cut) : "/"
    }
    function fileUri(path: string): string {
        return "file://" + path.split("/").map(encodeURIComponent).join("/")
    }
    function openWindow(folder: string, chosen: list<string>): void {
        const key = nextKey++
        asked[key] = { folder: folder, chosen: Array.from(chosen) }
        windows.append({ key: key })
    }
    function openProperties(paths: list<string>, rows: list<var>, window: string): void {
        if (paths.length === 0)
            return
        const key = nextKey++
        inspecting[key] = { paths: paths, rows: rows, window: window }
        inspected.append({ key: key })
    }
    function show(request: var): void {
        const listed = field => (request[field] ?? []).map(path => `${path}`)
        for (const folder of listed("folders"))
            openWindow(folder, [])
        const byFolder = {}
        for (const path of listed("items")) {
            const folder = parentOf(path)
            byFolder[folder] = (byFolder[folder] ?? []).concat([path])
        }
        for (const folder in byFolder)
            openWindow(folder, byFolder[folder])
        openProperties(listed("properties"), [], "")
    }
    function forget(model: ListModel, key: int): void {
        for (let i = 0; i < model.count; ++i) {
            if (model.get(i).key === key) {
                model.remove(i)
                break
            }
        }
        if (windows.count + inspected.count === 0)
            leave()
    }
    function closed(key: int): void {
        delete asked[key]
        forget(windows, key)
    }
    function propertiesClosed(key: int): void {
        delete inspecting[key]
        forget(inspected, key)
    }
    function leave(): void {
        Core.send("explorer.leaving", {})
        Qt.quit()
    }

    ListModel { id: windows }
    ListModel { id: inspected }

    Connections {
        target: Core
        function onConnectedChanged(): void {
            if (Core.connected)
                Core.send("explorer.ready", {})
        }
    }

    Topic {
        name: "explorer.events"
        onEvent: (name, data) => {
            if (name === "explorer.show")
                explorer.show(data)
            else if (name === "explorer.raise" && instantiator.count > 0)
                (instantiator.objectAt(instantiator.count - 1) as AppWindow).raise()
            else if (name === "explorer.close_all")
                explorer.leave()
        }
    }

    Instantiator {
        id: instantiator
        model: windows
        delegate: ExplorerWindow {
            app: explorer
        }
    }

    Instantiator {
        model: inspected
        delegate: PropertiesWindow {
            app: explorer
        }
    }
}
