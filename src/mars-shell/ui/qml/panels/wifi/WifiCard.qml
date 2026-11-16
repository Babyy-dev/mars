pragma ComponentBehavior: Bound
import QtQuick

PanelCard {
    id: wifi

    property bool following: false
    property bool isOpen: false
    signal closeAsked()
    readonly property bool ready: networks.ready && saved.ready && linkTopic.ready && prompts.ready

    function close(): void { closeAsked() }

    property Menu forgetMenu: Menu {}

    readonly property var s: info.data
    readonly property bool on: !!s.on
    readonly property var current: s.current ?? null
    readonly property var link: linkTopic.data

    readonly property var nets: networks.list
    readonly property var known: nets.filter(n => n.group === "known")
    readonly property var others: nets.filter(n => n.group !== "known")
    readonly property var savedRows: saved.list

    property string joining: ""
    property string error: ""

    readonly property var ask: prompts.list.find(p => p.kind === "wifi.passphrase") ?? null

    property string detail: ""
    property string detailFrom: "main"
    readonly property var detailKnown: {
        if (detail === "")
            return null
        const n = netOf(detail)
        const k = n && n.known ? n.known : detail
        return savedRows.find(r => r.id === k) ?? null
    }
    readonly property var detailNet: detail === "" ? null : netOf(detail) ?? (detailKnown ? netOfKnown(detailKnown.id) : null)
    readonly property bool detailJoined: !!detailNet && !!link.joined && link.id === detailNet.id
    readonly property string detailName: detailKnown ? detailKnown.name : detailNet ? detailNet.name : ""

    function netOf(path: string): var {
        if (current && current.id === path)
            return current
        return nets.find(n => n.id === path) ?? null
    }
    function netOfKnown(known: string): var {
        if (current && current.known === known)
            return current
        return nets.find(n => n.known === known) ?? null
    }

    function reply(what: string, then: var): var {
        const log = Core.logged(`wifi: ${what}`)
        return (ok, r) => {
            log(ok, r)
            if (!ok && r.code === "failed")
                fail(r.msg)
            if (then)
                then(ok, r)
        }
    }
    function fail(msg: string): void {
        error = msg
        errorTimer.restart()
    }


    function join(n: var): void {
        if (current && n.id === current.id && link.joined) {
            openDetails(n.id, "main")
            return
        }
        if (ask && ask.network !== n.id)
            cancelAsk()
        if (joining === n.id)
            return
        joining = n.id
        Core.call("wifi.join", { network: n.id }, reply("join", () => { if (wifi.joining === n.id) wifi.joining = "" }))
    }
    function answer(): void {
        const field = askField()
        if (!ask || !field || field.text === "")
            return
        Core.call("prompt.answer", { id: ask.id, text: field.text }, reply("answer"))
        field.clear()
    }
    function cancelAsk(): void {
        if (ask)
            Core.call("prompt.cancel", { id: ask.id }, reply("cancel"))
    }
    function askField(): var { return findIn(wifi, "wifi.ask.password") }
    function findIn(item: var, name: string): var {
        if (!item)
            return null
        if (item.objectName === name)
            return item
        for (let i = 0; i < item.children.length; ++i) {
            const f = findIn(item.children[i], name)
            if (f)
                return f
        }
        return null
    }
    function openDetails(path: string, from: string): void {
        if (!path)
            return
        detail = path
        detailFrom = from
        go("details")
    }
    function go(page: string): void {
        const forward = page !== "main" && !(page === "saved" && pages.current === "details")
        pages.go(page, forward)
        if (page === "other")
            otherPage.focusName()
    }
    function back(): void {
        go(pages.current === "details" ? detailFrom : "main")
    }
    function reset(words: var): void {
        const page = ["other", "saved", "details", "hotspot"].indexOf(words[0]) >= 0 ? words[0] : "main"
        wantDetails = page === "details"
        pages.jump(wantDetails ? "main" : page)
        detail = ""
        detailFrom = "main"
        joining = ""
        error = ""
        otherPage.reset()
        hotspot.reset()
        mainPage.list.toTop()
        if (wantDetails)
            showJoined()
    }
    function leave(): void {
        cancelAsk()
        hotspot.reset()
    }
    property bool wantDetails: false
    function showJoined(): void {
        if (!wantDetails || s.state === undefined || s.state === "loading")
            return
        wantDetails = false
        if (current)
            openDetails(current.known || current.id, "main")
    }
    onSChanged: showJoined()

    function stepBack(): bool {
        if (ask) {
            cancelAsk()
            return true
        }
        if (hotspot.editing) {
            hotspot.cancelEdits()
            return true
        }
        if (pages.current !== "main") {
            back()
            return true
        }
        return false
    }

    Binding {
        target: wifi
        property: "detailsShown"
        value: wifi.isOpen && pages.current === "details"
    }
    property bool detailsShown: false
    onDetailsShownChanged: Shell.setShown("wifi.details", detailsShown)
    Binding {
        target: wifi
        property: "hotspotShown"
        value: wifi.isOpen && pages.current === "hotspot"
    }
    property bool hotspotShown: false
    onHotspotShownChanged: Shell.setShown("wifi.hotspot", hotspotShown)

    onDetailNetChanged: checkDetail()
    onDetailKnownChanged: checkDetail()
    function checkDetail(): void {
        if (pages.current === "details" && detail !== "" && !detailNet && !detailKnown)
            go(detailFrom)
    }

    Timer { id: errorTimer; interval: Tokens.panelErrorMs; onTriggered: wifi.error = "" }

    Topic { id: info; name: "wifi" }
    Topic { id: networks; name: wifi.following ? "wifi.networks" : "" }
    Topic { id: saved; name: wifi.following ? "wifi.saved" : "" }
    Topic { id: linkTopic; name: wifi.following ? "wifi.link" : "" }
    Topic { id: prompts; name: wifi.following ? "prompts" : "" }
    onAskChanged: if (ask && pages.current !== "main") go("main")
    property Item asker: null
    function reveal(row: Item): void {
        asker = row
        askFocus.restart()
    }
    Timer {
        id: askFocus
        interval: 0
        onTriggered: {
            const f = wifi.askField()
            if (f) {
                f.clear()
                f.focusField()
            }
            const row = wifi.asker
            const r = row ? row.mapToItem(mainPage.list.flick.contentItem, 0, 0, row.width, row.height) : null
            if (r)
                mainPage.list.intoView(r.y, r.y + r.height)
        }
    }

    Pages {
        id: pages
        width: wifi.contentWidth
        backLabel: current === "details" && wifi.detailFrom === "saved" ? "Saved" : "Wi-Fi"
        onBack: wifi.back()

        WifiMainPage { id: mainPage; panel: wifi }
        WifiDetailsPage { panel: wifi; menu: wifi.forgetMenu }
        WifiOtherPage { id: otherPage; panel: wifi }
        WifiSavedPage { panel: wifi }
        Page {
            name: "hotspot"
            title: "Hotspot"
            HotspotPage {
                id: hotspot
                width: parent.width
                panel: wifi
                menu: wifi.forgetMenu
            }
        }
    }
}
