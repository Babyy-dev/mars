pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: bt
    name: "bluetooth"
    end: true
    contentReady: devices.ready && prompts.ready

    readonly property int cardWidth: 340
    readonly property int listMax: 560

    readonly property var adapter: info.data
    readonly property bool on: !!adapter.on
    property string detail: ""

    readonly property var mine: devices.list.filter(d => d.group === "mine")
    readonly property var others: devices.list.filter(d => d.group === "others")
    readonly property var selected: detail !== "" ? (mine.find(d => d.id === detail) ?? null) : null

    readonly property var ask: prompts.list.find(p => p.kind.startsWith("bt.")) ?? null
    readonly property bool pairing: devices.list.some(d => d.busy === "pairing")

    function reply(what: string): var { return Core.logged(`bluetooth: ${what}`) }
    function activate(d: var): void {
        if (d.busy)
            return
        if (!d.paired)
            Core.call("bluetooth.pair", { device: d.id }, reply("pair"))
        else if (d.connected)
            Core.call("bluetooth.disconnect", { device: d.id }, reply("disconnect"))
        else
            Core.call("bluetooth.connect", { device: d.id }, reply("connect"))
    }
    function answer(text: string): void {
        if (ask)
            Core.call("prompt.answer", { id: ask.id, text: text, ok: true }, reply("answer"))
    }
    function cancelPairing(): void {
        if (ask)
            Core.call("prompt.cancel", { id: ask.id }, reply("cancel"))
        else if (pairing)
            Core.call("bluetooth.cancel_pair", {}, reply("cancel pairing"))
    }
    property SettingsRow asker: null
    function reveal(row: SettingsRow): void {
        asker = row
        askFocus.restart()
    }
    Timer {
        id: askFocus
        interval: 0
        onTriggered: {
            const row = bt.asker
            const box = row ? row.belowItem as PairingAsk : null
            if (box)
                box.focusAnswer()
            const r = row ? row.mapToItem(list.flick.contentItem, 0, 0, row.width, row.height) : null
            if (r)
                list.intoView(r.y, r.y + r.height)
        }
    }
    function openDetails(d: var): void {
        detail = d.id
        pages.go("details")
    }
    function back(): void {
        pages.go("main")
        detail = ""
    }

    onClosing: cancelPairing()
    onOpening: {
        pages.jump("main")
        detail = ""
    }
    onKeyPressed: event => {
        if (event.key !== Qt.Key_Escape)
            return
        if (ask || pairing)
            cancelPairing()
        else if (pages.current !== "main")
            back()
        else
            return
        event.accepted = true
    }
    onSelectedChanged: if (detail !== "" && (selected === null || !on)) back()

    Topic { id: info; name: "bluetooth" }
    Topic { id: devices; name: bt.inUse ? "bluetooth.devices" : "" }
    Topic { id: prompts; name: bt.inUse ? "prompts" : "" }

    Menu { id: menu }

    component DeviceRow: SettingsRow {
        id: dr
        required property var device
        objectName: "bluetooth.device." + device.name
        size: "tall"
        indent: true
        title: device.name
        lead: device.glyph
        leadClass: device.connected ? "badge on" : "badge"
        sub: device.sub ?? ""
        value: device.value ?? ""
        valueNum: true
        clickable: true
        readonly property bool asking: !!bt.ask && bt.ask.device === device.id
        pending: !!device.busy
        busy: !!device.busy && !asking
        subError: !!device.error && !device.busy
        onClicked: bt.activate(device)
        below: asking ? askBox : null
        onAskingChanged: if (asking) bt.reveal(dr)
        Component {
            id: askBox
            PairingAsk {
                question: bt.ask
                onAnswered: text => bt.answer(text)
                onCancelled: bt.cancelPairing()
            }
        }
        trail: device.info ? infoButton : null
        Component {
            id: infoButton
            Button { objectName: "bluetooth.info." + dr.device.name; kind: "icon"; glyph: "\u{F02FD}"; onClicked: bt.openDetails(dr.device) }
        }
    }

    Glass {
        padded: true
        width: bt.cardWidth
        height: pages.implicitHeight + 2 * Tokens.pad + 2

        Pages {
            id: pages
            width: bt.cardWidth - 2 * Tokens.pad - 2
            backLabel: "Bluetooth"
            onBack: bt.back()

            Page {
                name: "main"
                Column {
                    width: parent.width
                    Group {
                        width: parent.width
                        SettingsRow {
                            id: hero
                            size: "tall"
                            title: "Bluetooth"
                            titleStrong: true
                            lead: bt.adapter.glyph ?? "\u{F00B2}"
                            leadClass: bt.on ? "badge on" : "badge"
                            sub: bt.adapter.sub ?? ""
                            trail: Component {
                                Switch {
                                    objectName: "bluetooth.power"
                                    checked: !!bt.adapter["switch"]
                                    enabled: !!bt.adapter.switchable
                                    onToggled: on => Core.call("bluetooth.power", { on: on }, bt.reply("power"))
                                }
                            }
                        }
                    }

                    ScrollBox {
                        id: list
                        width: parent.width
                        maxHeight: bt.listMax
                        visible: bt.on
                        Header { text: "My Devices"; visible: bt.mine.length > 0 }
                        Group {
                            width: parent.width
                            visible: bt.mine.length > 0
                            Repeater {
                                model: bt.mine
                                DeviceRow { required property var modelData; device: modelData }
                            }
                        }
                        Header { text: "Other Devices"; busy: !!bt.adapter.discovering }
                        Group {
                            width: parent.width
                            visible: bt.others.length > 0
                            Repeater {
                                model: bt.others
                                DeviceRow { required property var modelData; device: modelData }
                            }
                        }
                        Footer {
                            visible: bt.others.length === 0
                            bottomPadding: 4
                            text: bt.adapter.others_empty ?? ""
                        }
                    }

                    Column {
                        visible: !!bt.adapter.unavailable
                        width: parent.width
                        Txt {
                            width: parent.width
                            role: "empty"
                            bottomPadding: 8
                            horizontalAlignment: Text.AlignHCenter
                            wrapMode: Text.Wrap
                            text: "Bluetooth is unavailable"
                        }
                        Footer {
                            horizontalAlignment: Text.AlignHCenter
                            bottomPadding: 14
                            text: bt.adapter.unavailable ?? ""
                        }
                    }
                    Footer {
                        visible: !!bt.adapter.error
                        color: Theme.red
                        text: bt.adapter.error ?? ""
                    }
                }
            }

            Page {
                name: "details"
                title: bt.selected ? bt.selected.name : ""
                Column {
                    width: parent.width
                    Group {
                        width: parent.width
                        SettingsRow {
                            objectName: "bluetooth.detail.connect"
                            title: bt.selected && bt.selected.connected ? "Disconnect" : "Connect"
                            titleColor: Theme.accent
                            clickable: true
                            onClicked: if (bt.selected) Core.call(bt.selected.connected ? "bluetooth.disconnect" : "bluetooth.connect", { device: bt.selected.id }, bt.reply("connect"))
                        }
                    }
                    Item { width: 1; height: 14 }
                    Group {
                        width: parent.width
                        SettingsRow { title: "Type"; value: bt.selected ? bt.selected.kind : ""; valueNum: true }
                        SettingsRow { title: "Battery"; visible: !!bt.selected && !!bt.selected.battery; value: bt.selected && bt.selected.battery ? bt.selected.battery : ""; valueNum: true }
                        SettingsRow { title: "Address"; value: bt.selected ? bt.selected.address : ""; valueNum: true }
                    }
                    Item { width: 1; height: 14 }
                    Group {
                        width: parent.width
                        SettingsRow {
                            id: forget
                            objectName: "bluetooth.detail.forget"
                            title: "Forget This Device"
                            titleColor: Theme.red
                            clickable: true
                            held: menu.held === forget && menu.open
                            onClicked: {
                                menu.held = forget
                                menu.popup(forget, forget.width / 2, forget.height, [["Forget", () => {
                                    if (bt.selected)
                                        Core.call("bluetooth.forget", { device: bt.selected.id }, bt.reply("forget"))
                                    bt.back()
                                }, "danger"]], "Forget this device?")
                            }
                        }
                    }
                }
            }
        }
    }
}
