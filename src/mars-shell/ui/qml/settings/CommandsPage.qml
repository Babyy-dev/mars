pragma ComponentBehavior: Bound
import QtQuick

SearchedGroups {
    id: page

    readonly property bool coreConnected: Core.connected

    function searchText(command: var): string {
        const usages = command.usages.map(usage => `${usage.usage} ${usage.description}`).join(" ")
        return `${command.name} ${command.runs} ${command.summary} ${usages}`.toLowerCase()
    }
    function readCommands(): void {
        if (!coreConnected)
            return
        Core.call("settings.commands", {}, (ok, reply) => {
            page.error = ok ? "" : reply.msg ?? reply.code ?? ""
            if (ok)
                page.groups = reply.groups.map(group => ({
                    name: group.name,
                    items: group.commands.map(command => Object.assign({ search: page.searchText(command) }, command))
                }))
        })
    }
    function copy(text: string): void {
        Core.call("clipboard.copy", { text: text }, Core.logged("settings: copy"))
    }

    emptyText: "No commands"
    Component.onCompleted: readCommands()
    onCoreConnectedChanged: readCommands()

    row: SettingsRow {
        id: row
        required property var modelData
        readonly property var usages: modelData.usages.length > 0 ? modelData.usages
                                    : [{ usage: modelData.name, description: "" }]
        visible: page.matches(modelData)
        title: modelData.summary
        clickable: true
        expanded: page.accordion.opened === modelData.name
        onClicked: page.accordion.toggle(row, modelData.name)
        trail: Component {
            Keycap { text: row.modelData.name }
        }
        detail: Component {
            Column {
                id: lines
                padding: Tokens.pad
                spacing: Tokens.usageGap
                Txt {
                    width: lines.width - 2 * lines.padding
                    visible: row.modelData.runs !== ""
                    role: "caption"
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                    text: `Runs ${row.modelData.runs}`
                }
                Repeater {
                    model: row.usages
                    CommandUsage {
                        required property var modelData
                        width: lines.width - 2 * lines.padding
                        code: modelData.usage
                        description: modelData.description
                        onCopy: page.copy(modelData.usage)
                    }
                }
            }
        }
    }
}
