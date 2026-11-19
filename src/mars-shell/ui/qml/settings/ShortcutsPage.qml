pragma ComponentBehavior: Bound
import QtQuick

SearchedGroups {
    id: page

    readonly property bool coreConnected: Core.connected

    function searchText(binding: var): string {
        const keys = Array.from(binding.combos, combo => Array.from(combo).join(" ")).join(" ")
        return `${binding.description} ${keys}`.toLowerCase()
    }
    function readBindings(): void {
        if (!coreConnected)
            return
        Core.call("hypr.bindings", {}, (ok, reply) => {
            page.error = ok ? "" : reply.msg ?? reply.code ?? ""
            if (ok)
                page.groups = reply.groups.map(group => ({
                    name: group.name,
                    items: group.bindings.map(binding => Object.assign({ group: group.name, search: page.searchText(binding) }, binding))
                }))
        })
    }

    emptyText: "No shortcuts"
    Component.onCompleted: readBindings()
    onCoreConnectedChanged: readBindings()

    row: SettingsRow {
        id: row
        required property var modelData
        readonly property string key: `${modelData.group}\t${modelData.description}`
        visible: page.matches(modelData)
        title: modelData.description
        clickable: true
        expanded: page.accordion.opened === key
        onClicked: page.accordion.toggle(row, key)
        trail: Component {
            KeyCombos { combos: row.modelData.combos }
        }
        detail: Component {
            ShortcutDemo { binding: row.modelData }
        }
    }
}
