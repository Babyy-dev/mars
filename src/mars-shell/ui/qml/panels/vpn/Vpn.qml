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
    readonly property var places: placesTopic.list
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
        pages.home()
        act(key, "vpn.pick", { place: key }, null)
    }
    function autoPlace(key: string): void {
        pages.stepBack()
        Core.call("vpn.auto_place", { place: key }, reply("auto_place", null))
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
    function searchedList(): VpnPlaceList {
        return pages.current === "places" ? placesPage.placeList : pages.current === "auto-server" ? autoServerPage.placeList : null
    }

    onOpening: words => {
        const first = ["places", "servers", "auto-connect"].indexOf(words[0]) >= 0 ? words[0] : "main"
        pages.startAt(first)
        placesPage.placeList.reset()
        autoServerPage.placeList.reset()
        error = ""
    }
    onKeyPressed: event => {
        if (event.key !== Qt.Key_Escape)
            return
        const searched = searchedList()
        if (searched !== null && searched.clearQuery()) {
            event.accepted = true
        } else
            event.accepted = pages.stepBack()
    }

    Timer { id: errorTimer; interval: Tokens.panelErrorMs; onTriggered: vpn.error = "" }
    Topic { id: info; name: "vpn" }
    Topic { id: placesTopic; name: vpn.inUse ? "vpn.places" : "" }

    Menu { id: sharedMenu }

    PanelCard {
        id: card

        Pages {
            id: pages
            width: card.contentWidth
            mainName: "VPN"

            VpnMainPage { id: mainPage; panel: vpn }
            VpnPlacesPage { id: placesPage; panel: vpn }
            VpnServersPage { panel: vpn; menu: sharedMenu }
            VpnAutoConnectPage { panel: vpn; menu: sharedMenu }
            VpnAutoServerPage { id: autoServerPage; panel: vpn }
            VpnWarpPage { panel: vpn }
        }
    }
}
