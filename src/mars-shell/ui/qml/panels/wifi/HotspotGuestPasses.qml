pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: guests
    required property HotspotPage hotspot
    readonly property alias group: passGroup
    function rowFor(id: string): Item { return passRepeater.lead(id) }
    width: parent.width

    component PassRow: SettingsRow {
        required property var modelData
    }

    Header { visible: guests.hotspot.passes !== null; text: "Guest Passes" }
    Group {
        id: passGroup
        width: parent.width
        visible: guests.hotspot.passes !== null
        Repeater {
            id: passRepeater
            model: guests.hotspot.passes ?? []
            function lead(id: string): Item {
                for (let i = 0; i < count; ++i) {
                    const row = itemAt(i) as PassRow
                    if (row && row.modelData.id === id)
                        return row
                }
                return null
            }
            PassRow {
                id: passRow2
                size: "tall"
                indent: true
                title: modelData.used ? (modelData.device || "") : "Not used yet"
                lead: modelData.used ? guests.hotspot.deviceGlyph(modelData.device) : Tokens.glyphQr
                sub: modelData.joined_at ? Format.joined(modelData.joined_at) : (modelData.sub ?? "")
                subNum: true
                tip: modelData.used ? "" : "Show its QR code"
                clickable: !modelData.used
                onClicked: guests.hotspot.enlarge(modelData.password, passRow2, "Guest pass · works on one device")
                trail: Component {
                    Button {
                        id: removeButton
                        kind: "plain"
                        text: "Remove"
                        onClicked: guests.hotspot.menu.confirm(removeButton, "Remove", "Remove this guest pass?" + (passRow2.modelData.used ? " Its device is sent off." : ""),
                                                () => Core.call("hotspot.pass_remove", { id: passRow2.modelData.id }, guests.hotspot.reply("pass_remove", null)))
                    }
                }
            }
        }
        SettingsRow {
            title: "New Guest Pass"
            titleColor: Theme.accent
            clickable: true
            onClicked: guests.hotspot.newPass()
        }
    }
    Footer { visible: guests.hotspot.passes !== null; text: "Each pass works on one device only." }
}
