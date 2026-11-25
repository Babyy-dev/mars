pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: devices
    required property HotspotPage hotspot
    width: parent.width

    Header { visible: devices.hotspot.isOn && devices.hotspot.listOf(devices.hotspot.hs.clients) !== null; text: "Devices" }
    Group {
        width: parent.width
        visible: devices.hotspot.clients.length > 0
        Repeater {
            model: devices.hotspot.clients
            SettingsRow {
                id: client
                required property var modelData
                size: "tall"
                indent: true
                title: modelData.name || (modelData.mac ?? "").toUpperCase()
                lead: devices.hotspot.deviceGlyph(modelData.name)
                sub: [`↓ ${Format.bytes(modelData.down ?? 0)}  ↑ ${Format.bytes(modelData.up ?? 0)}`, modelData.ip ?? ""].filter(part => part !== "").join(" · ")
                subNum: true
                tip: modelData.tooltip ?? ""
                trail: Component {
                    Button {
                        id: blockButton
                        kind: "plain"
                        text: "Block"
                        onClicked: devices.hotspot.menu.confirm(blockButton, "Block", `Block “${client.title}”?`,
                                                () => Core.call("hotspot.block", { mac: client.modelData.mac }, devices.hotspot.reply("block", null)))
                    }
                }
            }
        }
    }
    EmptyState { visible: devices.hotspot.isOn && devices.hotspot.listOf(devices.hotspot.hs.clients) !== null && devices.hotspot.clients.length === 0; text: "No devices connected" }

    Header { visible: devices.hotspot.blocked.length > 0; text: "Blocked" }
    Group {
        width: parent.width
        visible: devices.hotspot.blocked.length > 0
        Repeater {
            model: devices.hotspot.blocked
            SettingsRow {
                id: blockedRow
                required property var modelData
                title: String(modelData).toUpperCase()
                trail: Component {
                    Button { kind: "plain"; text: "Unblock"; onClicked: Core.call("hotspot.unblock", { mac: blockedRow.modelData }, devices.hotspot.reply("unblock", null)) }
                }
            }
        }
    }
}
