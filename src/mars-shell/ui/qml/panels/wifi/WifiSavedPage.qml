pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property WifiCard panel
    name: "saved"
    title: "Saved Networks"
    backName: "Saved"

    ScrollBox {
        width: parent.width
        maxHeight: Tokens.savedListMax
        Group {
            width: parent.width
            Repeater {
                model: page.panel.savedRows
                SettingsRow {
                    required property var modelData
                    objectName: "wifi.saved." + modelData.name
                    size: "tall"
                    title: modelData.name
                    sub: [Format.joined(modelData.joined_at), modelData.sub].filter(Boolean).join(" · ")
                    chevron: true
                    clickable: true
                    onClicked: page.panel.openDetails(modelData.id)
                }
            }
            SettingsRow {
                visible: page.panel.savedRows.length === 0
                title: "None yet"
                titleColor: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            }
        }
        Footer {
            text: "Wi-Fi joins these by itself when they're in range, unless Auto-Join is off. Forgetting one deletes its password."
        }
    }
}
