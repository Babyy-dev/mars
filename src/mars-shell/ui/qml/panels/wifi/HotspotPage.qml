pragma ComponentBehavior: Bound
import QtQuick

ScrollBox {
    id: page

    required property var panel
    required property var menu
    readonly property string glyphHotspot: "\u{F0003}"
    readonly property string glyphDevice: "\u{F011C}"
    readonly property string glyphLaptop: "\u{F0322}"
    readonly property string glyphEye: "\u{F0208}"
    readonly property string glyphEyeOff: "\u{F0209}"
    readonly property string glyphQr: "\u{F0432}"
    readonly property var laptopWords: ["laptop", "book", "pc", "desktop", "mac", "thinkpad"]

    maxHeight: Tokens.hotspotPageMax

    readonly property bool full: Core.catalog.indexOf("hotspot") >= 0
    Topic { id: hsFull; name: page.full && page.panel.isOpen ? "hotspot" : "" }
    Topic { id: hsRead; name: !page.full && page.panel.isOpen ? "wifi.hotspot" : "" }
    readonly property var hs: full ? hsFull.data : hsRead.data
    readonly property string st: hs.state ?? "off"
    readonly property bool running: hs.running !== undefined ? !!hs.running : st !== "off"
    readonly property bool isOn: running && st === "on"
    readonly property bool busy: running && ["on", "waiting", "error"].indexOf(st) < 0
    readonly property bool hasPassword: typeof hs.password === "string"
    readonly property var pending: isOn && Array.isArray(hs.pending) ? hs.pending : []
    readonly property var clients: isOn && Array.isArray(hs.clients) ? hs.clients.filter(c => !pending.some(w => w.mac === c.mac)) : []
    readonly property var blocked: Array.isArray(hs.blocked) ? hs.blocked : []
    readonly property var passes: Array.isArray(hs.passes) ? hs.passes : null
    property string asked: ""
    property bool reveal: false
    property bool qrShown: false
    property var qrRows: []
    property string qrFor: ""
    property string error: ""
    property string editMsg: ""
    readonly property bool editing: nameEdit.editing || passEdit.editing

    function sub(): string {
        if (hs.subtitle)
            return hs.subtitle
        if (!running)
            return "Off"
        return st === "on" ? "On" : st === "waiting" ? "Waiting for Wi-Fi" : st === "error" ? "Not running"
             : asked === "stop" ? "Stopping…" : "Starting…"
    }
    function deviceGlyph(name: string): string {
        const n = (name || "").toLowerCase()
        return laptopWords.some(w => n.indexOf(w) >= 0) ? glyphLaptop : glyphDevice
    }
    function joinUri(name: string, password: string): string {
        const esc = t => t.replace(/([\\;,:"])/g, "\\$1")
        return `WIFI:T:WPA;S:${esc(name)};P:${esc(password)};;`
    }
    function reply(what: string, then: var): var {
        const log = Core.logged(`wifi: hotspot ${what}`)
        return (ok, r) => {
            log(ok, r)
            if (!ok && r.code === "failed") {
                page.error = r.msg
                errorTimer.restart()
            }
            if (then)
                then(ok, r)
        }
    }
    function power(on: bool): void {
        asked = on ? "start" : "stop"
        error = ""
        Core.call("hotspot.power", { on: on }, reply("power", () => page.asked = ""))
    }
    function set(change: var, edit: var): void {
        Core.call("hotspot.set", change, (ok, r) => {
            Core.logged("wifi: hotspot set")(ok, r)
            if (edit)
                edit.resolve(ok ? "" : (r.msg || r.code))
            else
                reply("set")(ok, r)
            if (ok) {
                page.editMsg = ""
                if (page.qrShown)
                    page.makeQr()
            }
        })
        return null
    }
    function makeQr(): void {
        if (!hasPassword)
            return
        const text = joinUri(hs.name ?? "", hs.password)
        if (text === qrFor && qrRows.length)
            return
        qrFor = text
        Core.call("hotspot.qr", { text: text }, (ok, r) => {
            if (ok && r.rows) {
                page.qrRows = r.rows
                return
            }
            Core.logged("wifi: hotspot.qr")(ok, r)
            page.error = "Couldn't make the QR code"
            errorTimer.restart()
            page.qrShown = false
        })
    }
    function toggleQr(): void {
        qrShown = !qrShown
        if (qrShown)
            makeQr()
    }
    function enlarge(password: string, source: Item, note: string): void {
        bigPassword = password
        bigNote = note
        Core.call("hotspot.qr", { text: joinUri(hs.name ?? "", password) }, (ok, r) => {
            if (!ok || !r.rows) {
                page.error = "Couldn't make the QR code"
                errorTimer.restart()
                return
            }
            page.bigRows = r.rows
            lightbox.open(source)
        })
    }
    property var bigRows: []
    property string bigPassword: ""
    property string bigNote: ""
    function newPass(): void {
        Core.call("hotspot.pass_new", {}, reply("pass_new", (ok, r) => {
            if (ok && r.id)
                page.showNew = r.id
        }))
    }
    property string showNew: ""
    onPassesChanged: if (showNew !== "" && passes) {
        const g = passes.find(x => x.id === showNew)
        if (g) {
            showNew = ""
            Qt.callLater(() => page.enlarge(g.password, page.passButton(g.id) ?? guests.group, "Guest pass · works on one device"))
        }
    }
    function passButton(id: string): Item { return guests.rowFor(id) }
    function confirm(item: Item, heading: string, name: string, then: var): void {
        menu.held = null
        menu.under(item, [[name, then, "danger"]], heading)
    }
    function cancelEdits(): void {
        nameEdit.cancel()
        passEdit.cancel()
        editMsg = ""
    }
    function reset(): void {
        cancelEdits()
        reveal = false
        qrShown = false
        qrFor = ""
        qrRows = []
        error = ""
        if (lightbox.isOpen)
            lightbox.close()
        toTop()
    }
    onRunningChanged: if (asked !== "" && running === (asked === "start")) asked = ""
    Timer { id: errorTimer; interval: Tokens.hotspotErrorMs; onTriggered: page.error = "" }

    HotspotSwitches { hotspot: page }
    Footer {
        visible: text !== ""
        color: Theme.red
        text: page.error !== "" ? page.error : page.running && page.st === "error" ? (page.hs.error ?? "Something went wrong") : ""
    }

    Grow {
        width: parent.width
        open: page.running
        Column {
            width: parent.width

            HotspotWaiting { hotspot: page }
            Header { text: "Network" }
            Group {
                width: parent.width
                SettingsRow {
                    id: nameRow
                    objectName: "wifi.hotspot.name"
                    title: "Name"
                    value: page.hs.name ?? ""
                    clickable: page.full
                    onClicked: nameEdit.begin(page.hs.name ?? "")
                }
                SettingsRow {
                    id: passRow
                    visible: page.hasPassword
                    title: "Password"
                    value: !page.hasPassword ? "" : page.reveal ? page.hs.password : "•".repeat(Math.min(page.hs.password.length, Tokens.maskedLength))
                    clickable: true
                    onClicked: passEdit.begin(page.hs.password)
                    extra: Component {
                        Item {
                            width: (passEdit.editing ? random.implicitWidth : eye.implicitWidth) + Tokens.controlGap
                            height: Tokens.iconButton
                            Button {
                                id: eye
                                x: Tokens.controlGap
                                visible: !passEdit.editing
                                kind: "icon"
                                glyph: page.reveal ? page.glyphEyeOff : page.glyphEye
                                onClicked: page.reveal = !page.reveal
                            }
                            Button {
                                id: random
                                x: Tokens.controlGap
                                visible: passEdit.editing
                                kind: "plain"
                                text: "Random"
                                onClicked: Core.call("hotspot.random_password", {}, (ok, r) => {
                                    if (ok && r.password)
                                        passEdit.setText(r.password)
                                })
                            }
                        }
                    }
                }
                SettingsRow {
                    visible: page.hasPassword
                    title: page.qrShown ? "Hide QR Code" : "Show QR Code"
                    titleColor: Theme.accent
                    clickable: true
                    onClicked: page.toggleQr()
                }
            }
            Footer { visible: page.editMsg !== ""; color: Theme.red; text: page.editMsg }

            Column {
                width: parent.width
                visible: page.qrShown && page.qrRows.length > 0
                topPadding: Tokens.qrAbove
                QrTile {
                    id: qrTile
                    anchors.horizontalCenter: parent.horizontalCenter
                    rows: page.qrRows
                    onClicked: page.enlarge(page.hs.password, qrTile, "")
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                }
                Footer { horizontalAlignment: Text.AlignHCenter; topPadding: Tokens.qrCaptionGap; text: "Scan to join" }
            }

            HotspotGuestPasses { id: guests; hotspot: page }
            HotspotDevices { hotspot: page }
        }
    }

    InlineEdit {
        id: nameEdit
        row: nameRow
        maxLength: Tokens.hotspotNameMax
        commit: t => page.set({ name: t.trim() }, nameEdit)
        onFailed: why => page.editMsg = why
    }
    InlineEdit {
        id: passEdit
        row: passRow
        mono: true
        maxLength: Tokens.hotspotPasswordMax
        commit: t => page.set({ password: t }, passEdit)
        onFailed: why => page.editMsg = why
    }

    Lightbox {
        id: lightbox
        hero: bigTile
        QrTile {
            id: bigTile
            anchors.horizontalCenter: parent.horizontalCenter
            rows: page.bigRows
            times: Tokens.qrBig
        }
        QrCaption {
            anchors.horizontalCenter: parent.horizontalCenter
            name: page.hs.name ?? ""
            password: page.bigPassword
            note: page.bigNote
        }
    }
}
