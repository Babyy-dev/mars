pragma ComponentBehavior: Bound
import QtQuick

Page {
    id: page
    required property Vpn panel
    readonly property var warp: page.panel.s.warp ?? { place: "", action: "" }
    name: "warp"
    title: "Cloudflare WARP"

    ScrollBox {
        width: parent.width
        height: Math.max(Tokens.subPageMinHeight, page.panel.mainHeight - Tokens.navHeight)
        maxHeight: height
        Footer { text: "A free VPN from Cloudflare. No account, no data limit." }
        Header { text: "Protects you on Wi-Fi you don't trust" }
        Footer { text: "Everything you send is encrypted until it reaches Cloudflare, so a café, hotel or airport network can't see it or change it." }
        Header { text: "Doesn't change your country" }
        Footer { text: "Sites see a Cloudflare address near you, so it won't unlock shows or prices from other countries." }
        Header { text: "Cloudflare sees where you go" }
        Footer { text: "As your internet provider would without it. Cloudflare says it doesn't sell this or use it for ads." }
        Header { text: "Adding it" }
        Footer { text: "Signs this computer up with Cloudflare once, without your name or email, and asks for your password to save it. The key that protects the connection is made on this computer. Adding it accepts Cloudflare's terms of service for WARP." }
        Gap { visible: page.warp.action !== "" }
        Group {
            visible: page.warp.action !== ""
            width: parent.width
            SettingsRow {
                objectName: "vpn.warp.connect"
                title: page.warp.action
                titleColor: Theme.accent
                clickable: true
                onClicked: page.panel.pick(page.warp.place)
            }
        }
    }
}
