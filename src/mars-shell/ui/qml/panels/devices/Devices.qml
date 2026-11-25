pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: devices
    name: "devices"
    end: true

    readonly property bool listening: isOpen
    onListeningChanged: Shell.setShown("devices", listening)

    function sendFiles(key: string): void {
        close()
        Core.call("link.send", { key: key }, Core.logged("link.send"))
    }
    function reveal(id: var): void {
        close()
        Launch.call("link.reveal", { id: id }, Core.logged("link.reveal"))
    }

    function openFile(path: string): void {
        close()
        Launch.call("handlers.open", { paths: [path] }, Core.logged("handlers.open"))
    }

    Topic { id: info; name: "link.devices" }
    Topic { id: drag; name: "drag" }

    PanelCard {
        id: card
        DevicesBody {
            width: card.contentWidth
            view: info.data
            dropping: drag.data.active === true && drag.data.sendable === true
            onFilesAsked: key => devices.sendFiles(key)
            onFolderAsked: id => devices.reveal(id)
            onFileAsked: path => devices.openFile(path)
        }
    }
}
