pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: center
    name: "notifications"
    end: false

    readonly property int cardWidth: 360
    readonly property int listMax: 640

    readonly property bool dnd: !!state.data.dnd
    property var groups: []
    readonly property var surfaces: [toasts]

    function regroup(): void {
        const by = {}
        const out = []
        for (const r of historyTopic.list) {
            if (!(r.group in by)) {
                by[r.group] = { key: r.group, app: r.app, notes: [] }
                out.push(by[r.group])
            }
            by[r.group].notes.push(r)
        }
        groups = out
    }

    function logged(what: string): var { return Core.logged(`notifications: ${what}`) }
    function activate(note: var): void {
        Core.call("notify.invoke", { id: note.id, key: "default" }, logged("invoke"))
        if (note["default"] && isOpen)
            close()
    }
    function action(note: var, key: string): void { Core.call("notify.invoke", { id: note.id, key: key }, logged("invoke")) }
    function copyCode(note: var): void { Core.call("notify.copy_code", { id: note.id }, logged("copy")) }
    function dismiss(note: var): void {
        replyDrafts.drop(note.id)
        Core.call("notify.dismiss", { id: note.id }, logged("dismiss"))
    }
    function reply(note: var, text: string): void { Core.call("notify.reply", { id: note.id, text: text }, logged("reply")) }
    function clear(group: var): void {
        if (group === undefined)
            Core.call("notify.clear", {}, logged("clear"))
        else
            Core.call("notify.clear_group", { group: group }, logged("clear"))
    }
    function setDnd(on: bool): void { Core.call("notify.dnd", { on: on, from: "center" }, logged("dnd")) }

    onKeyPressed: event => {
        if (event.key === Qt.Key_Delete && (event.modifiers & Qt.ControlModifier)) {
            center.clear()
            event.accepted = true
        }
    }

    Topic { id: state; name: "notify" }
    Topic { id: historyTopic; name: "notify.list" }
    Connections {
        target: historyTopic
        function onListChanged() { center.regroup() }
    }
    Component.onCompleted: regroup()

    ReplyDrafts { id: replyDrafts }
    Toasts {
        id: toasts
        history: historyTopic
        handlers: center
        drafts: replyDrafts
    }

    Glass {
        id: glass
        padded: true
        width: center.cardWidth + 2 * Tokens.pad + 2
        height: col.implicitHeight + 2 * Tokens.pad + 2

        Column {
            id: col
            width: center.cardWidth

            Item {
                width: parent.width
                height: Math.max(headline.implicitHeight, dndButton.implicitHeight) + 2
                Txt {
                    id: headline
                    x: 10
                    y: 2
                    height: parent.height - 2
                    role: "headline"
                    text: "Notifications"
                }
                PillButton {
                    id: dndButton
                    objectName: "notifications.dnd"
                    x: parent.width - width
                    y: 2 + (parent.height - 2 - height) / 2
                    glyph: "\u{F0594}"
                    text: "Do Not Disturb"
                    active: center.dnd
                    onClicked: center.setDnd(!center.dnd)
                    HoverHandler {
                        onHoveredChanged: hovered && center.dnd ? Tip.hover(dndButton, "On: new ones arrive here quietly") : Tip.leave(dndButton)
                    }
                }
            }

            PauseAsk {
                width: parent.width
                following: center.inUse
            }

            ScrollBox {
                id: list
                width: parent.width
                maxHeight: center.listMax
                visible: center.groups.length > 0
                Repeater {
                    model: center.groups
                    Column {
                        id: group
                        required property var modelData
                        width: list.width
                        Item {
                            width: parent.width
                            height: 14 + 24 + 6
                            Txt {
                                x: 10
                                y: 14
                                height: 24
                                width: parent.width - 20 - clearOne.width - 6
                                role: "header"
                                elide: Text.ElideRight
                                text: group.modelData.app
                            }
                            Button {
                                id: clearOne
                                kind: "plain"
                                text: "Clear"
                                x: parent.width - 10 - width
                                y: 14
                                height: 24
                                onClicked: center.clear(group.modelData.key)
                            }
                        }
                        Repeater {
                            model: group.modelData.notes
                            NoteCard {
                                required property var modelData
                                required property int index
                                objectName: "notifications.card." + modelData.id
                                width: list.width
                                note: modelData
                                drafts: replyDrafts
                                gap: index > 0 ? 6 : 0
                                onActivate: center.activate(modelData)
                                onAction: key => center.action(modelData, key)
                                onCopyCode: center.copyCode(modelData)
                                onDismiss: center.dismiss(modelData)
                                onReplied: text => center.reply(modelData, text)
                            }
                        }
                    }
                }
            }

            Item {
                visible: center.groups.length > 1
                width: parent.width
                height: clearAll.height + 8
                Button {
                    id: clearAll
                    objectName: "notifications.clearAll"
                    y: 8
                    kind: "plain"
                    filled: true
                    text: "Clear All"
                    width: parent.width
                    onClicked: center.clear()
                }
            }

            Column {
                visible: center.groups.length === 0
                width: parent.width
                Glyph {
                    width: parent.width
                    topPadding: 36
                    bottomPadding: 6
                    text: "\u{F009A}"
                    font.pixelSize: Tokens.glyphVacant
                    color: Theme.alpha(Theme.fg, Tokens.quietAlpha)
                }
                Txt {
                    width: parent.width
                    bottomPadding: 36
                    horizontalAlignment: Text.AlignHCenter
                    role: "meta"
                    text: "No notifications"
                }
            }
        }
    }
}
