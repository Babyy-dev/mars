pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: waiting
    required property HotspotPage hotspot
    width: parent.width

    Header { visible: waiting.hotspot.pending.length > 0; text: "Waiting to Join" }
    Group {
        width: parent.width
        visible: waiting.hotspot.pending.length > 0
        Repeater {
            model: waiting.hotspot.pending
            SettingsRow {
                id: waitingRow
                required property var modelData
                size: "tall"
                indent: true
                title: modelData.name || "Unnamed device"
                lead: waiting.hotspot.deviceGlyph(modelData.name)
                sub: (modelData.mac ?? "").toUpperCase()
                subNum: true
                trail: Component {
                    Row {
                        spacing: Tokens.controlGap
                        Button { kind: "plain"; text: "Block"; onClicked: Core.call("hotspot.block", { mac: waitingRow.modelData.mac }, waiting.hotspot.reply("block", null)) }
                        Button { kind: "primary"; text: "Allow"; onClicked: Core.call("hotspot.allow", { mac: waitingRow.modelData.mac }, waiting.hotspot.reply("allow", null)) }
                    }
                }
            }
        }
    }
}
