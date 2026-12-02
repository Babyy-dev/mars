pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Vpn panel
    required property Menu menu
    name: "auto-connect"
    title: "Auto-Connect"

    ScrollBox {
        width: parent.width
        height: Math.max(Tokens.subPageMinHeight, page.panel.mainHeight - Tokens.navHeight)
        maxHeight: height
        Group {
            width: parent.width
            SettingsRow {
                title: "Connect on Untrusted Wi-Fi"
                trail: Component {
                    Switch {
                        objectName: "vpn.auto"
                        checked: !!page.panel.s.auto
                        act: (on, done) => Core.call("vpn.auto", { on: on }, page.panel.reply("auto", done))
                    }
                }
            }
            SettingsRow {
                objectName: "vpn.row.auto.server"
                title: "Server"
                value: page.panel.s.auto_title ?? ""
                chevron: true
                clickable: true
                onClicked: page.pages.enter("auto-server")
            }
        }
        Footer { text: page.panel.s.auto_footer ?? "" }
        Header { text: "Trusted Networks" }
        Group {
            width: parent.width
            Repeater {
                model: page.panel.s.trusted ?? []
                SettingsRow {
                    id: trusted
                    required property string modelData
                    title: modelData
                    trail: Component {
                        RowButton {
                            id: um
                            danger: true
                            glyph: Tokens.glyphRemove
                            tip: "Stop trusting it"
                            onClicked: page.menu.confirm(um, "Stop trusting", `Stop trusting “${trusted.modelData}”?`, () => Core.call("vpn.untrust", { ssid: trusted.modelData }, page.panel.reply("untrust", null)))
                        }
                    }
                }
            }
            SettingsRow {
                objectName: "vpn.trust"
                visible: !!page.panel.s.trust_offer
                title: `Trust “${page.panel.s.trust_offer ?? ""}”`
                titleColor: Theme.accent
                clickable: true
                onClicked: Core.call("vpn.trust", { ssid: page.panel.s.trust_offer }, page.panel.reply("trust", null))
            }
            SettingsRow {
                visible: !(page.panel.s.trusted && page.panel.s.trusted.length) && !page.panel.s.trust_offer
                title: "None"
                titleColor: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            }
        }
    }
}
