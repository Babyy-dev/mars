pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property WifiCard panel
    name: "main"

    readonly property string glyphRefresh: "\u{F0450}"
    readonly property alias list: list

    Column {
        width: parent.width
        Group {
            width: parent.width
            SettingsRow {
                size: "tall"
                title: "Wi-Fi"
                titleStrong: true
                lead: page.panel.s.glyph ?? ""
                leadClass: page.panel.on ? "badge on" : "badge"
                sub: page.panel.s.sub ?? ""
                trail: Component {
                    Switch {
                        objectName: "wifi.power"
                        checked: !!page.panel.s["switch"]
                        enabled: !!page.panel.s.switchable
                        onToggled: on => Core.call("wifi.power", { on: on }, page.panel.reply("power", () => checked = Qt.binding(() => !!page.panel.s["switch"])))
                    }
                }
            }
        }

        Gap { wide: false; visible: !!page.panel.current }
        Group {
            width: parent.width
            visible: !!page.panel.current
            SettingsRow {
                objectName: "wifi.current"
                title: page.panel.current ? page.panel.current.name : ""
                lead: page.panel.current ? page.panel.current.glyph : ""
                sub: page.panel.current ? (page.panel.s.portal ? "Sign-in required" : page.panel.current.sub) : ""
                subNum: true
                check: true
                chevron: true
                clickable: true
                onClicked: if (page.panel.current) page.panel.openDetails(page.panel.current.known || page.panel.current.id, "main")
            }
            SettingsRow {
                objectName: "wifi.signin"
                visible: !!page.panel.current && !!page.panel.s.portal
                title: "Sign In to Network…"
                titleColor: Theme.accent
                clickable: true
                onClicked: {
                    Core.call("wifi.signin", {}, page.panel.reply("signin"))
                    page.panel.close()
                }
            }
        }

        Header {
            visible: !!page.panel.s.lists
            text: page.panel.s.list_title ?? "Networks"
            busy: !!page.panel.s.scanning
            trail: page.panel.s.scanning ? null : rescan
            Component {
                id: rescan
                Button {
                    objectName: "wifi.rescan"
                    kind: "icon"
                    glyph: page.glyphRefresh
                    onClicked: Core.call("wifi.scan", {}, page.panel.reply("scan"))
                    HoverHandler { onHoveredChanged: hovered ? Tip.hover(parent, "Scan again") : Tip.leave(parent) }
                }
            }
        }
        ScrollBox {
            id: list
            width: parent.width
            maxHeight: Tokens.networkListMax
            visible: !!page.panel.s.lists
            Group {
                width: parent.width
                visible: page.panel.known.length > 0
                Repeater {
                    model: page.panel.known
                    NetworkRow { required property var modelData; panel: page.panel; net: modelData }
                }
            }
            Header {
                visible: page.panel.known.length > 0 && page.panel.others.length > 0
                text: "Other Networks"
            }
            Group {
                width: parent.width
                visible: page.panel.others.length > 0
                Repeater {
                    model: page.panel.others
                    NetworkRow { required property var modelData; panel: page.panel; net: modelData }
                }
            }
            Footer {
                visible: page.panel.nets.length === 0
                bottomPadding: Tokens.subLeadGap
                text: page.panel.s.list_empty ?? ""
            }
        }

        Column {
            width: parent.width
            visible: !!page.panel.s.more
            topPadding: Tokens.groupGap
            Group {
                width: parent.width
                SettingsRow {
                    objectName: "wifi.row.hotspot"
                    title: "Personal Hotspot"
                    value: page.panel.s.hotspot ?? ""
                    valueNum: true
                    chevron: true
                    clickable: true
                    onClicked: page.panel.go("hotspot")
                }
                SettingsRow {
                    objectName: "wifi.row.other"
                    title: "Other Network…"
                    chevron: true
                    clickable: true
                    onClicked: page.panel.go("other")
                }
                SettingsRow {
                    objectName: "wifi.row.saved"
                    title: "Saved Networks"
                    value: page.panel.s.saved ?? ""
                    valueNum: true
                    chevron: true
                    clickable: true
                    onClicked: page.panel.go("saved")
                }
            }
        }

        Footer {
            visible: page.panel.error !== "" || !!page.panel.s.error
            color: Theme.red
            text: page.panel.error !== "" ? page.panel.error : (page.panel.s.error ?? "")
        }
    }
}
