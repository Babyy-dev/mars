pragma ComponentBehavior: Bound
import QtQuick

PillRow {
    id: folderBar
    required property string service

    visible: choices.length > 0
    height: visible ? implicitHeight : 0
    choices: folders.list.map(folder => ({ key: folder.key, name: folder.name, count: folder.count ?? 0 }))

    Topic { id: folders; name: folderBar.service !== "" ? `inbox.folders/${folderBar.service}` : "" }
}
