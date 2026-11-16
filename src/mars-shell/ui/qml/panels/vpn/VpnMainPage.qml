pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Vpn panel
    name: "main"

    readonly property string glyphOff: "\u{F0499}"
    readonly property string glyphWait: "\u{F0780}"
    readonly property string glyphEarth: "\u{F059F}"

    Column {
        width: parent.width
        Group {
            width: parent.width
            SettingsRow {
                size: "tall"
                title: "VPN"
                titleStrong: true
                lead: page.panel.busy === "" ? page.glyphOff : page.panel.connecting ? page.glyphWait : (page.panel.s.badge ?? page.glyphOff)
                leadClass: page.panel.busy === null && page.panel.s.badge_on ? "badge on"
                         : page.panel.busy === null && page.panel.s.badge_alert ? "badge alert" : "badge"
                sub: page.panel.error !== "" ? page.panel.error : page.panel.connecting ? "Connecting…" : page.panel.busy === "" ? "Disconnecting…" : (page.panel.s.line ?? "")
                subNum: true
                subError: page.panel.error !== "" || (page.panel.busy === null && !!page.panel.s.line_error)
                tip: page.panel.error !== "" ? page.panel.error : (page.panel.s.line_tip ?? "")
                trail: Component {
                    Switch {
                        objectName: "vpn.power"
                        checked: (!!page.panel.s.power || page.panel.connecting) && page.panel.busy !== ""
                        enabled: page.panel.busy === null && !!page.panel.s.power_sensitive
                        onToggled: on => {
                            page.panel.power(on)
                            checked = Qt.binding(() => (!!page.panel.s.power || page.panel.connecting) && page.panel.busy !== "")
                        }
                    }
                }
            }
            SettingsRow { title: "Location"; value: page.panel.busy !== null ? "—" : (page.panel.s.location ?? "") }
            SettingsRow { title: "IP Address"; value: page.panel.busy !== null ? "—" : (page.panel.s.ip ?? ""); valueNum: true }
        }
        Header { text: "Server" }
        Group {
            width: parent.width
            SettingsRow {
                objectName: "vpn.server"
                title: page.panel.s.server ? page.panel.s.server.title : ""
                lead: page.panel.s.server ? page.panel.s.server.glyph : page.glyphEarth
                leadClass: "flag"
                value: page.panel.s.server ? page.panel.s.server.value : ""
                chevron: true
                clickable: true
                onClicked: page.panel.go("places")
            }
        }
        Header { text: "Options" }
        Group {
            width: parent.width
            SettingsRow {
                title: "Kill Switch"
                trail: Component {
                    Switch {
                        objectName: "vpn.killswitch"
                        checked: page.panel.ksBusy ? page.panel.ksWant : !!page.panel.s.killswitch
                        enabled: !page.panel.ksBusy
                        onToggled: on => {
                            page.panel.killswitch(on)
                            checked = Qt.binding(() => page.panel.ksBusy ? page.panel.ksWant : !!page.panel.s.killswitch)
                        }
                    }
                }
            }
            SettingsRow {
                objectName: "vpn.row.ondemand"
                title: "Connect on Demand"
                value: page.panel.s.on_demand ?? ""
                chevron: true
                clickable: true
                onClicked: page.panel.go("on-demand")
            }
            SettingsRow {
                objectName: "vpn.row.servers"
                title: "Manage Servers"
                value: page.panel.s.manage ?? ""
                chevron: true
                clickable: true
                onClicked: page.panel.go("servers")
            }
        }
    }
}
