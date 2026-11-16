pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Vpn panel
    required property Menu menu
    name: "on-demand"
    title: "Connect on Demand"

    ScrollBox {
        width: parent.width
        height: Math.max(Tokens.subPageMinHeight, page.panel.mainHeight - Tokens.navHeight)
        maxHeight: height
        Group {
            width: parent.width
            SettingsRow {
                title: "Connect on Demand"
                trail: Component {
                    Switch {
                        objectName: "vpn.auto"
                        checked: !!page.panel.s.auto
                        onToggled: on => Core.call("vpn.auto", { on: on }, page.panel.reply("auto", () => checked = Qt.binding(() => !!page.panel.s.auto)))
                    }
                }
            }
        }
        Footer { text: "Turns the VPN on when you join Wi-Fi that isn't trusted, and off again on Wi-Fi that is." }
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
                            onClicked: page.menu.under(um, [["Stop trusting", () => Core.call("vpn.untrust", { ssid: trusted.modelData }, page.panel.reply("untrust")), "danger"]],
                                                  `Stop trusting “${trusted.modelData}”?`)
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
                onClicked: Core.call("vpn.trust", { ssid: page.panel.s.trust_offer }, page.panel.reply("trust"))
            }
            SettingsRow {
                visible: !(page.panel.s.trusted && page.panel.s.trusted.length) && !page.panel.s.trust_offer
                title: "None"
                titleColor: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            }
        }
    }
}
