pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property WifiCard panel
    required property Menu menu
    name: "details"
    title: panel.detailName

    readonly property var settings: panel.netSettings
    readonly property bool showsAddresses: panel.detailJoined || panel.addressesEditable
    readonly property bool showsPassword: panel.configurable && !!settings.has_password
    readonly property string knownId: panel.detailKnown ? panel.detailKnown.id : ""
    property string password: ""
    property var qrRows: []
    property bool shown: false
    property bool qrShown: false
    property string askedBy: ""
    readonly property bool asking: askedBy !== ""
    property int asks: 0
    readonly property bool fetched: password !== ""

    onKnownIdChanged: forgetPassword()

    function addressValue(setting: var, live: string): string {
        const manual = !!setting && !!setting.manual
        if (!page.panel.detailJoined)
            return manual ? "Manual" : "Automatic"
        return manual ? `Manual · ${live}` : live
    }

    function withPassword(row: string, then: var): void {
        if (fetched) {
            then()
            return
        }
        if (!panel.detailKnown || asking)
            return
        askedBy = row
        const ask = ++asks
        Core.call("wifi.password", { known: panel.detailKnown.id }, (ok, r) => {
            if (ask !== page.asks)
                return
            page.askedBy = ""
            if (!ok) {
                page.panel.reply("password", null)(ok, r)
                return
            }
            page.password = r.password
            page.qrRows = r.qr ?? []
            then()
        })
    }
    function forgetPassword(): void {
        ++asks
        askedBy = ""
        password = ""
        qrRows = []
        shown = false
        qrShown = false
        if (lightbox.isOpen)
            lightbox.close()
    }
    function toggleShown(): void {
        if (shown)
            shown = false
        else
            withPassword("password", () => { page.shown = true })
    }
    function toggleQr(): void {
        if (qrShown)
            qrShown = false
        else
            withPassword("qr", () => { page.qrShown = true })
    }

    ScrollBox {
        id: details
        width: parent.width
        maxHeight: Tokens.wifiPageMax
        Group {
            width: parent.width
            visible: page.panel.detailJoined
            SettingsRow { title: "Signal"; value: page.panel.link.signal ?? ""; valueNum: true }
            SettingsRow { title: "Band"; value: page.panel.link.band ?? ""; valueNum: true }
            SettingsRow { title: "Link Speed"; value: page.panel.link.speed ?? ""; valueNum: true }
            SettingsRow { title: "Security"; value: page.panel.link.security ?? ""; valueNum: true }
            SettingsRow { title: "Connected For"; value: page.panel.link.time ?? ""; valueNum: true }
        }
        Header { visible: page.showsAddresses; text: "Addresses" }
        Group {
            width: parent.width
            visible: page.showsAddresses
            SettingsRow {
                objectName: "wifi.detail.ip"
                title: "IP Address"
                value: page.addressValue(page.settings.ip, page.panel.link.ip4 ?? "")
                valueNum: page.panel.detailJoined
                chevron: page.panel.addressesEditable
                clickable: page.panel.addressesEditable
                onClicked: page.panel.openAddressPage("ip")
            }
            SettingsRow { title: "IPv6 Address"; visible: page.panel.detailJoined && !!page.panel.link.ip6_shown; value: page.panel.link.ip6 ?? ""; valueNum: true }
            SettingsRow { title: "Router"; visible: page.panel.detailJoined; value: page.panel.link.router ?? ""; valueNum: true }
            SettingsRow {
                objectName: "wifi.detail.dns"
                title: "DNS"
                value: page.addressValue(page.settings.dns, page.panel.link.dns ?? "")
                valueNum: page.panel.detailJoined
                chevron: page.panel.addressesEditable
                clickable: page.panel.addressesEditable
                onClicked: page.panel.openAddressPage("dns")
            }
            SettingsRow { title: "Access Point"; visible: page.panel.detailJoined; value: page.panel.link.bssid ?? ""; valueNum: true }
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
                        act: (on, done) => Core.call("wifi.autojoin", { known: page.panel.detailKnown.id, on: on }, page.panel.reply("autojoin", done))
                    }
                }
            }
            SettingsRow {
                visible: page.panel.configurable || page.panel.settingsLoading
                enabled: page.panel.configurable
                title: "Private Address"
                trail: page.panel.configurable ? privateSwitch : null
                Component {
                    id: privateSwitch
                    Switch {
                        objectName: "wifi.detail.private"
                        checked: !!page.settings.private
                        act: (on, done) => Core.call("wifi.private", { known: page.panel.detailKnown.id, on: on }, page.panel.reply("private", done))
                    }
                }
            }
            PasswordRow {
                objectName: "wifi.detail.password"
                visible: page.showsPassword
                password: page.password
                shown: page.shown
                copyable: true
                busy: page.askedBy === "password"
                clickable: !page.shown && !page.asking
                onClicked: page.toggleShown()
                onEyeClicked: page.toggleShown()
            }
            QrToggleRow {
                objectName: "wifi.detail.qr"
                visible: page.showsPassword
                qrShown: page.qrShown
                busy: page.askedBy === "qr"
                clickable: !page.asking
                onClicked: page.toggleQr()
            }
            SettingsRow { title: "Security"; visible: !page.panel.detailJoined; value: page.panel.detailKnown ? page.panel.detailKnown.kind : "" }
            SettingsRow { title: "Last Joined"; visible: !page.panel.detailJoined; value: page.panel.detailKnown ? Format.lastJoined(page.panel.detailKnown.joined_at) : "" }
        }
        Footer { visible: page.panel.error !== ""; tone: "danger"; text: page.panel.error }

        ScanToJoin {
            width: parent.width
            scroller: details
            rows: page.qrRows
            shown: page.qrShown
            onTapped: tile => lightbox.open(tile)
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
                    page.pages.home()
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
                    Core.call("wifi.disconnect", {}, page.panel.reply("disconnect", null))
                    page.pages.home()
                }
            }
            SettingsRow {
                id: forget
                objectName: "wifi.detail.forget"
                visible: !!page.panel.detailKnown
                title: "Forget This Network"
                destructive: true
                clickable: true
                onClicked: page.menu.confirm(forget, "Forget", "Forget this network?", () => {
                    if (page.panel.detailKnown)
                        Core.call("wifi.forget", { known: page.panel.detailKnown.id }, page.panel.reply("forget", null))
                    page.pages.stepBack()
                })
            }
        }

        JoinLightbox {
            id: lightbox
            rows: page.qrRows
            name: page.panel.detailName
            password: page.password
        }
    }
}
