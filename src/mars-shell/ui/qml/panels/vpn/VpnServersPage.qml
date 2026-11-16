pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Vpn panel
    required property Menu menu
    name: "servers"
    title: "Manage Servers"

    readonly property var rows: servers.list
    readonly property var getFiles: [["Mullvad", "https://mullvad.net/en/account/wireguard-config"],
                                      ["Proton VPN", "https://account.protonvpn.com/downloads"]]

    Topic { id: servers; name: page.panel.inUse ? "vpn.servers" : "" }

    ScrollBox {
        width: parent.width
        height: Math.max(Tokens.subPageMinHeight, page.panel.mainHeight - Tokens.navHeight)
        maxHeight: height
        Group {
            width: parent.width
            Repeater {
                model: page.rows
                SettingsRow {
                    id: server
                    required property var modelData
                    size: "tall"
                    indent: true
                    title: modelData.title
                    lead: modelData.glyph
                    sub: modelData.sub ?? ""
                    trail: Component {
                        RowButton {
                            id: rm
                            danger: true
                            glyph: Tokens.glyphRemove
                            tip: "Remove"
                            onClicked: page.menu.under(rm, [["Remove", () => page.panel.aside("vpn.remove", { names: server.modelData.names }), "danger"]],
                                                  `Remove “${server.modelData.title}”?`)
                        }
                    }
                }
            }
            SettingsRow {
                visible: page.rows.length === 0
                title: "No servers yet"
                titleColor: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            }
        }
        Gap {}
        Group {
            width: parent.width
            SettingsRow {
                objectName: "vpn.add"
                title: "Add Servers…"
                titleColor: Theme.accent
                clickable: true
                onClicked: page.panel.aside("vpn.import", {})
            }
        }
        Footer { text: "Mullvad: the WireGuard zip from your account. Proton: one WireGuard file per server." }
        Header { text: "Get Files" }
        Group {
            width: parent.width
            Repeater {
                model: page.getFiles
                SettingsRow {
                    required property var modelData
                    title: modelData[0]
                    clickable: true
                    onClicked: {
                        page.panel.close()
                        Core.call("spawn.cmd", { argv: ["xdg-open", modelData[1]], app: true }, page.panel.reply("open"))
                    }
                    extra: Component { RowMark { outward: true; text: Tokens.glyphOutward } }
                }
            }
        }
    }
}
