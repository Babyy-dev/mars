pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property WifiCard panel
    required property Menu menu
    name: "details"

    Column {
        width: parent.width
        Group {
            width: parent.width
            visible: page.panel.detailJoined
            SettingsRow { title: "Signal"; value: page.panel.link.signal ?? ""; valueNum: true }
            SettingsRow { title: "Band"; value: page.panel.link.band ?? ""; valueNum: true }
            SettingsRow { title: "Link Speed"; value: page.panel.link.speed ?? ""; valueNum: true }
            SettingsRow { title: "Security"; value: page.panel.link.security ?? ""; valueNum: true }
            SettingsRow { title: "Connected For"; value: page.panel.link.time ?? ""; valueNum: true }
        }
        Header { visible: page.panel.detailJoined; text: "Addresses" }
        Group {
            width: parent.width
            visible: page.panel.detailJoined
            SettingsRow { title: "IP Address"; value: page.panel.link.ip4 ?? ""; valueNum: true }
            SettingsRow { title: "IPv6 Address"; visible: !!page.panel.link.ip6_shown; value: page.panel.link.ip6 ?? ""; valueNum: true }
            SettingsRow { title: "Router"; value: page.panel.link.router ?? ""; valueNum: true }
            SettingsRow { title: "DNS"; value: page.panel.link.dns ?? ""; valueNum: true }
            SettingsRow { title: "Access Point"; value: page.panel.link.bssid ?? ""; valueNum: true }
        }

        Gap { visible: !!page.panel.detailKnown }
        Group {
            width: parent.width
            visible: !!page.panel.detailKnown
            SettingsRow {
                title: "Auto-Join"
                trail: Component {
                    Switch {
                        objectName: "wifi.detail.auto"
                        checked: page.panel.detailKnown ? !!page.panel.detailKnown.auto : false
                        onToggled: on => Core.call("wifi.autojoin", { known: page.panel.detailKnown.id, on: on }, page.panel.reply("autojoin", () => checked = Qt.binding(() => page.panel.detailKnown ? !!page.panel.detailKnown.auto : false)))
                    }
                }
            }
            SettingsRow { title: "Security"; visible: !page.panel.detailJoined; value: page.panel.detailKnown ? page.panel.detailKnown.kind : "" }
            SettingsRow { title: "Last Joined"; visible: !page.panel.detailJoined; value: page.panel.detailKnown ? page.panel.detailKnown.last : "" }
        }

        Gap {}
        Group {
            width: parent.width
            SettingsRow {
                objectName: "wifi.detail.join"
                visible: !!page.panel.detailNet && !page.panel.detailJoined
                title: "Join This Network"
                titleColor: Theme.accent
                clickable: true
                onClicked: {
                    const n = page.panel.detailNet
                    page.panel.go("main")
                    page.panel.join(n)
                }
            }
            SettingsRow {
                objectName: "wifi.detail.disconnect"
                visible: page.panel.detailJoined
                title: "Disconnect"
                titleColor: Theme.accent
                clickable: true
                onClicked: {
                    Core.call("wifi.disconnect", {}, page.panel.reply("disconnect"))
                    page.panel.go("main")
                }
            }
            SettingsRow {
                id: forget
                objectName: "wifi.detail.forget"
                visible: !!page.panel.detailKnown
                title: "Forget This Network"
                titleColor: Theme.red
                clickable: true
                held: page.menu.held === forget && page.menu.open
                onClicked: {
                    page.menu.held = forget
                    page.menu.under(forget, [["Forget", () => {
                        if (page.panel.detailKnown)
                            Core.call("wifi.forget", { known: page.panel.detailKnown.id }, page.panel.reply("forget"))
                        page.panel.back()
                    }, "danger"]], "Forget this network?")
                }
            }
        }
    }
}
