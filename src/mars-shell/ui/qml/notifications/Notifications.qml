pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: center
    name: "notifications"
    end: false

    readonly property int cardWidth: 380
    readonly property int listMax: 640

    readonly property bool dnd: !!state.data.dnd
    readonly property real dndUntil: state.data.dnd_until ?? 0
    readonly property list<int> dndHours: [1, 2, 4, 8]
    property bool choosingDnd: false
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
    function setDnd(on: bool, hours: int): void {
        choosingDnd = false
        const asked = { on: on, from: "center" }
        if (hours > 0)
            asked.for_s = hours * 3600
        Core.call("notify.dnd", asked, logged("dnd"))
    }

    onDndChanged: choosingDnd = false
    onIsOpenChanged: if (!isOpen) choosingDnd = false

    onKeyPressed: event => {
        if (event.key === Qt.Key_Delete && (event.modifiers & Qt.ControlModifier)) {
            center.clear()
            event.accepted = true
        } else if (event.key === Qt.Key_Escape && center.choosingDnd) {
            center.choosingDnd = false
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

    PanelCard {
        cardWidth: center.cardWidth

        TapHandler {
            enabled: center.choosingDnd
            onTapped: center.choosingDnd = false
        }

        Header {
            first: true
            role: "headline"
            text: "Notifications"
            trail: Component {
                Row {
                    spacing: Tokens.dndChoiceGap
                    PillButton {
                        objectName: "notifications.dnd"
                        visible: !center.choosingDnd
                        glyph: Tokens.glyphMoon
                        text: center.dnd && center.dndUntil > 0 ? "Until " + Format.timeOfDay(new Date(center.dndUntil * 1000))
                            : "Do Not Disturb"
                        active: center.dnd
                        tip: center.dnd ? "On: new ones arrive here quietly" : ""
                        onClicked: {
                            if (center.dnd)
                                center.setDnd(false, 0)
                            else
                                center.choosingDnd = true
                        }
                    }
                    Reveal {
                        open: center.choosingDnd
                        slideRight: false
                        keepRoom: false
                        onOpenChanged: if (open) wave.run()
                        Row {
                            id: hours
                            spacing: Tokens.dndChoiceGap
                            Repeater {
                                model: center.dndHours
                                PillButton {
                                    required property int modelData
                                    objectName: "notifications.dnd." + modelData
                                    text: modelData + " h"
                                    tip: modelData === 1 ? "Quiet for an hour" : `Quiet for ${modelData} hours`
                                    onClicked: center.setDnd(true, modelData)
                                }
                            }
                            PillButton {
                                objectName: "notifications.dnd.always"
                                text: "∞"
                                tip: "Quiet until you turn it off"
                                onClicked: center.setDnd(true, 0)
                            }
                        }
                        PopIn { id: wave; row: hours }
                    }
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
                    Header {
                        text: group.modelData.app
                        trail: Component {
                            Button {
                                kind: "plain"
                                text: "Clear"
                                height: Tokens.headerBox
                                onClicked: center.clear(group.modelData.key)
                            }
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

        EmptyState {
            visible: center.groups.length === 0
            glyph: Tokens.glyphBell
            text: "No notifications"
        }
    }
}
