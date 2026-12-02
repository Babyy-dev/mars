pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Vpn panel
    readonly property VpnPlaceList placeList: places
    readonly property var choices: page.panel.s.auto_choices ?? []
    name: "auto-server"
    title: "Server"

    VpnPlaceList {
        id: places
        width: parent.width
        panel: page.panel
        rows: page.panel.places
        chosen: page.panel.s.auto_choice ?? ""
        connects: false
        tag: "vpn.auto"
        emptyText: "No servers yet. Add some under Manage Servers."
        onPicked: key => page.panel.autoPlace(key)

        Group {
            visible: page.choices.length > 0
            width: parent.width
            Repeater {
                model: page.choices
                SettingsRow {
                    id: autoChoice
                    required property var modelData
                    objectName: "vpn.auto.place." + modelData.id
                    indent: true
                    title: modelData.title
                    value: modelData.value
                    check: modelData.id === places.chosen
                    clickable: true
                    onClicked: page.panel.autoPlace(autoChoice.modelData.id)
                }
            }
        }
    }
}
