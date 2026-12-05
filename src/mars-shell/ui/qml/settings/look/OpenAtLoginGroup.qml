pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: group

    required property SettingsPage host
    readonly property var entries: entriesTopic.data.entries ?? []

    function setOn(id: string, on: bool, done: var): void {
        host.runFor(`startup.${id}`, "startup.set", { id: id, on: on }, done)
    }
    function remove(id: string): void {
        host.runFor(`startup.${id}`, "startup.remove", { id: id }, null)
    }

    width: parent ? parent.width : implicitWidth

    Topic { id: entriesTopic; name: "startup.entries" }
    Item {
        AddStartupAppDialog { id: addDialog }
    }
    Header { text: "Open at login" }
    PageNote { text: "Changes apply at your next login." }
    Gap {}
    SettingsGroup {
        Repeater {
            model: group.entries.length
            SettingsRow {
                id: entryRow
                required property int index
                readonly property var entry: group.entries[index] ?? ({ id: "", name: "", on: false, installed: true, removable: false })
                title: entry.name
                lead: Tokens.glyphApps
                iconNames: entry.icon ? [entry.icon] : null
                sub: entry.installed ? "" : "Not installed"
                trail: Component {
                    Row {
                        spacing: Tokens.controlGap
                        Button {
                            visible: entryRow.entry.removable
                            anchors.verticalCenter: parent.verticalCenter
                            text: "Remove"
                            filled: true
                            onClicked: group.remove(entryRow.entry.id)
                        }
                        Switch {
                            visible: entryRow.entry.installed
                            anchors.verticalCenter: parent.verticalCenter
                            checked: entryRow.entry.on
                            act: (on, done) => group.setOn(entryRow.entry.id, on, done)
                        }
                    }
                }
            }
        }
        SettingsRow {
            title: "Apps that open when you log in."
            titleColor: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            trail: Component {
                Button {
                    text: "Add app…"
                    filled: true
                    onClicked: addDialog.begin()
                }
            }
        }
    }
    Gap {}
    SettingsGroup {
        SettingsRow {
            title: "Mars services"
            value: "Activity"
            lead: Tokens.glyphActivity
            chevron: true
            clickable: true
            onClicked: group.host.run("settings.open", { page: "activity" }, null)
        }
    }
}
