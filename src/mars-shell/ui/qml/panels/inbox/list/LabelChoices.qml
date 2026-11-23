pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: labels

    property string service
    readonly property var names: folders.list.filter(row => !!row.label).map(row => row.name)
    readonly property bool offered: names.length > 0 || !folders.ready

    function entry(chat: string, on: var): var {
        return ["Labels…", ["Labels", () => labels.checklist(chat, on)]]
    }
    function checklist(chat: string, on: var): var {
        return names.map(name => {
            let ticked = on.indexOf(name) >= 0
            const flip = () => {
                ticked = !ticked
                Core.call("inbox.label", { service: labels.service, chat: chat, label: name, on: ticked }, Core.logged("inbox: label"))
            }
            return [name, flip, ticked ? "checked" : "unchecked"]
        })
    }

    Topic { id: folders; name: labels.service !== "" ? `inbox.folders/${labels.service}` : "" }
}
