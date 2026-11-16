pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: launcher
    name: "launcher"
    hangs: false
    lowLatency: true

    readonly property int cardWidth: 800
    readonly property real top: 0.2
    readonly property int icon: 28
    readonly property int picks: 9
    readonly property int proseLines: 3

    property int gen: 0
    property int blankGen: -1
    property string text: ""
    property var rows: []
    property int sel: 0
    property bool altHeld: false
    property int rev: Tokens.noSeq
    property var armedIds: []
    property var armedTitles: ({})
    property double openedAt: 0

    Topic { id: results; name: "launcher.results" }
    Connections {
        target: results
        function onChanged() { launcher.take() }
    }

    function ask(t: string): void {
        gen += 1
        text = t
        Core.send("launcher.query", { gen: gen, text: t })
        if (Shell.timing)
            Shell.mark(search, `q${gen}`)
    }

    function take(): void {
        const d = results.data
        if (!d || d.gen === undefined)
            return
        if (d.gen !== gen && !(text === "" && d.gen === blankGen))
            return
        const before = rows[sel] ? rows[sel].id : ""
        const next = d.rows ?? []
        let i = 0
        if (d.keep && before !== "") {
            const k = next.findIndex(r => r.id === before)
            if (k >= 0)
                i = k
        }
        rows = next
        sel = i
        altHeld = false
        rev = d.rev ?? Tokens.noSeq
        armedIds = d.armed ?? []
        armedTitles = ({})
        if (Shell.timing)
            Shell.mark(list, `r${d.gen}`)
        if (Shell.now() - openedAt < 0.15)
            Qt.callLater(grow.settle)
    }

    function move(step: int): void {
        if (rows.length)
            sel = Math.max(0, Math.min(rows.length - 1, sel + step))
    }

    function activate(i: int, alt: bool): void {
        const r = rows[i]
        if (!r || r.note)
            return
        const args = { gen: gen, row: r.id, alt: alt }
        if (rev !== Tokens.noSeq)
            args.rev = rev
        Core.call("launcher.activate", args, (ok, res) => {
            if (!ok) {
                Core.logged(`launcher: ${r.id}`)(ok, res)
                return
            }
            if (res.title)
                launcher.armedTitles = Object.assign({}, launcher.armedTitles, { [r.id]: res.title })
            if (res.armed)
                launcher.sel = launcher.rows.findIndex(row => row.id === r.id)
            if (res.close !== false && launcher.isOpen)
                launcher.close()
        })
    }

    function key(event: var): void {
        const ctrl = (event.modifiers & Qt.ControlModifier) !== 0
        const alt = (event.modifiers & Qt.AltModifier) !== 0
        const k = event.key
        if (k === Qt.Key_Alt) {
            altHeld = true
            return
        }
        if (alt && k >= Qt.Key_1 && k <= Qt.Key_9) {
            const n = k - Qt.Key_1
            if (n < rows.length)
                activate(n, false)
        } else if (k === Qt.Key_Down || k === Qt.Key_Tab || (ctrl && (k === Qt.Key_J || k === Qt.Key_N))) {
            move(1)
        } else if (k === Qt.Key_Up || k === Qt.Key_Backtab || (ctrl && (k === Qt.Key_K || k === Qt.Key_P))) {
            move(-1)
        } else if (k === Qt.Key_Return || k === Qt.Key_Enter) {
            activate(sel, (event.modifiers & Qt.ShiftModifier) !== 0)
        } else {
            return
        }
        event.accepted = true
    }
    function keyUp(event: var): void {
        if (event.key === Qt.Key_Alt)
            altHeld = false
    }
    onKeyPressed: event => key(event)

    onOpening: {
        openedAt = Shell.now()
        presence.x = Math.round((width - cardWidth) / 2)
        presence.y = Math.floor(height * top) + 50
        presence.origin = Qt.point(0.5, 0)
        search.setText("")
        ask("")
        grow.settle()
        search.focusField()
    }
    onGone: {
        search.setText("")
        ask("")
        blankGen = gen
        armedIds = []
        armedTitles = ({})
    }
    Component.onCompleted: {
        ask("")
        blankGen = gen
    }

    Glass {
        padded: true
        width: launcher.cardWidth
        height: col.implicitHeight + 2 * Tokens.pad + 2

        Column {
            id: col
            width: launcher.cardWidth - 2 * Tokens.pad - 2

            Field {
                id: search
                objectName: "launcher.search"
                width: parent.width
                kind: "hero"
                placeholder: "Search apps, windows, or the web"
                onEdited: t => launcher.ask(t)
                onKeyPressed: event => launcher.key(event)
                onKeyReleased: event => launcher.keyUp(event)
            }

            Grow {
                id: grow
                width: parent.width
                open: launcher.rows.length > 0

                Column {
                    id: list
                    width: grow.width

                    Divider { above: 0 }

                    Repeater {
                        model: launcher.rows
                        ListRow {
                            id: item
                            required property var modelData
                            required property int index
                            objectName: "launcher.row." + index
                            selected: index === launcher.sel
                            onClicked: launcher.activate(index, false)

                            Item {
                                width: parent.width
                                height: Math.max(launcher.icon, texts.implicitHeight)

                                Lead {
                                    id: lead
                                    anchors.verticalCenter: parent.verticalCenter
                                    lead: item.modelData.lead
                                    size: launcher.icon
                                }
                                Column {
                                    id: texts
                                    x: launcher.icon + 12
                                    width: caption.x - 12 - x
                                    anchors.verticalCenter: parent.verticalCenter
                                    Txt {
                                        width: parent.width
                                        role: item.modelData.prose ? "" : "title"
                                        text: launcher.armedTitles[item.modelData.id] ?? (launcher.armedIds.indexOf(item.modelData.id) >= 0 ? item.modelData.confirm : item.modelData.title)
                                        elide: Text.ElideRight
                                        wrapMode: item.modelData.prose ? Text.Wrap : Text.NoWrap
                                        maximumLineCount: item.modelData.prose ? launcher.proseLines : 1
                                    }
                                    Txt {
                                        width: parent.width
                                        visible: !!item.modelData.sub
                                        role: "meta"
                                        text: item.modelData.sub ?? ""
                                        elide: Text.ElideRight
                                        maximumLineCount: 1
                                    }
                                }
                                Txt {
                                    id: caption
                                    x: parent.width - width
                                    anchors.verticalCenter: parent.verticalCenter
                                    role: "caption"
                                    num: true
                                    text: launcher.altHeld && item.index < launcher.picks ? `Alt+${item.index + 1}` : item.modelData.caption
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
