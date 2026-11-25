pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: vpn
    name: "vpn"
    end: true

    readonly property var s: info.data
    property var busy: null
    property bool ksBusy: false
    property bool ksWant: false
    property string error: ""
    readonly property real mainHeight: mainPage.implicitHeight
    readonly property bool connecting: busy !== null && busy !== ""

    function reply(what: string, then: var): var {
        const log = Core.logged(`vpn: ${what}`)
        return (ok, r) => {
            log(ok, r)
            if (!ok && r.code === "failed") {
                vpn.error = r.msg
                errorTimer.restart()
            }
            if (then)
                then(ok, r)
        }
    }
    function act(busyAs: var, verb: string, args: var, then: var): void {
        if (busy !== null) {
            if (then)
                then(false, {})
            return
        }
        busy = busyAs
        error = ""
        Core.call(verb, args, reply(verb, (ok, r) => {
            vpn.busy = null
            if (then)
                then(ok, r)
        }))
    }
    function power(on: bool, then: var): void {
        if (busy !== null || on === !!s.power) {
            if (then)
                then(false, {})
            return
        }
        if (!on)
            act("", "vpn.down", {}, then)
        else
            act(s.here ?? "", "vpn.up", s.here ? { place: s.here } : {}, then)
    }
    function pick(key: string): void {
        go("main")
        act(key, "vpn.pick", { place: key }, null)
    }
    function killswitch(on: bool, then: var): void {
        if (ksBusy || on === !!s.killswitch) {
            if (then)
                then(false, {})
            return
        }
        ksBusy = true
        ksWant = on
        error = ""
        Core.call("vpn.killswitch", { on: on }, reply("killswitch", (ok, r) => {
            vpn.ksBusy = false
            if (then)
                then(ok, r)
        }))
    }
    function aside(verb: string, args: var): void {
        close()
        Core.call(verb, args, reply(verb, () => vpn.open(["servers"])))
    }
    function go(page: string): void {
        pages.go(page, null)
    }

    onOpening: words => {
        pages.jump(["places", "servers", "on-demand"].indexOf(words[0]) >= 0 ? words[0] : "main")
        placesPage.reset()
        error = ""
    }
    onKeyPressed: event => {
        if (event.key !== Qt.Key_Escape)
            return
        if (pages.current === "places" && placesPage.clearQuery()) {
            event.accepted = true
        } else
            event.accepted = pages.stepBack()
    }

    Timer { id: errorTimer; interval: Tokens.panelErrorMs; onTriggered: vpn.error = "" }
    Topic { id: info; name: "vpn" }

    Menu { id: sharedMenu }

    PanelCard {
        id: card

        Pages {
            id: pages
            width: card.contentWidth
            backLabel: "VPN"
            onBack: vpn.go("main")

            VpnMainPage { id: mainPage; panel: vpn }
            VpnPlacesPage { id: placesPage; panel: vpn }
            VpnServersPage { panel: vpn; menu: sharedMenu }
            VpnOnDemandPage { panel: vpn; menu: sharedMenu }
        }
    }
}
