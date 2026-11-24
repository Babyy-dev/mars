pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: body

    required property var view
    property bool dropping: false
    property list<string> opened: []
    property Menu moreMenu: Menu {}

    signal filesAsked(string key)
    signal folderAsked(var id)
    signal fileAsked(string path)

    readonly property var listed: view.devices ?? []
    readonly property var transfers: view.transfers ?? []
    readonly property bool anyFinished: transfers.some(transfer => transfer.state !== "sending" && transfer.state !== "receiving")

    function toggle(key: string): void {
        opened = opened.includes(key) ? opened.filter(each => each !== key) : opened.concat([key])
    }
    function askMore(from: Item, device: var): void {
        const forget = [[Tokens.glyphDelete, "Forget This Device"], () => Qt.callLater(() => body.askForget(from, device)), "danger"]
        const choices = device.reachable === false ? [forget] : [[[Tokens.glyphSend, "Send Files…"], () => body.filesAsked(device.key)], null, forget]
        moreMenu.under(from, choices, "")
    }
    function askForget(from: Item, device: var): void {
        moreMenu.confirm(from, "Forget", `Forget “${device.name}”? It has to be paired again to connect.`,
                         () => Core.call("link.forget", { key: device.key }, Core.logged("link.forget")))
    }
    function send(key: string, drop: DragEvent): void {
        drop.acceptProposedAction()
        Core.call("link.send", dropped.sendArgs(key, drop), Core.logged("link.send"))
    }

    onListedChanged: order.follow(listed.map(device => device.key))
    Component.onCompleted: order.follow(listed.map(device => device.key))

    DroppedThings { id: dropped }
    KeyOrder { id: order }

    ReflowColumn {
        width: body.width
        Repeater {
            model: order
            Column {
                id: entry
                required property string key
                required property int index
                readonly property var device: body.listed.find(each => each.key === key) ?? ({ key: key })
                width: body.width
                topPadding: index > 0 ? Tokens.deviceSectionGap : 0
                DeviceSection {
                    device: entry.device
                    open: body.opened.includes(entry.key)
                    dropping: body.dropping
                    onToggled: body.toggle(entry.key)
                    onMoreAsked: from => body.askMore(from, entry.device)
                    onDropped: drop => body.send(entry.key, drop)
                }
            }
        }
    }

    Header {
        visible: body.transfers.length > 0
        text: "Transfers"
        trail: body.anyFinished ? clearButton : null
        Component {
            id: clearButton
            Button {
                text: "Clear"
                onClicked: Core.call("link.clear_transfers", {}, Core.logged("link.clear_transfers"))
            }
        }
    }
    ScrollBox {
        visible: body.transfers.length > 0
        width: body.width
        maxHeight: Tokens.transferListMax
        Group {
            width: parent.width
            Repeater {
                model: body.transfers
                TransferRow {
                    onFolderAsked: body.folderAsked(modelData.id)
                    onOpenAsked: body.fileAsked(modelData.path)
                }
            }
        }
    }
}
