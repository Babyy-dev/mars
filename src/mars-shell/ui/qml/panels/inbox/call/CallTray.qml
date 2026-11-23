pragma ComponentBehavior: Bound
import QtQuick

Grow {
    id: tray
    required property CallCard card
    property string which: ""
    readonly property bool adding: open && which === "adding"
    property string search: ""
    readonly property var calledIds: (card.call.people ?? []).filter(person => person[2] === "connected").map(person => person[0]).concat([card.call.chat ?? ""])
    readonly property var people: found.list.filter(row => row.type === "chat" && !row.group && calledIds.indexOf(row.chat) < 0)

    open: false

    function toggle(next: string): void {
        if (open && which === next) {
            close()
            return
        }
        which = next
        open = true
        if (next === "adding") {
            field.text = ""
            search = ""
            field.input.forceActiveFocus()
        }
    }
    function close(): void { open = false }

    Timer { id: settle; interval: Tokens.callSearchSettleMs; onTriggered: tray.search = field.text.trim() }
    Topic {
        id: found
        name: tray.adding ? `inbox.chats/${tray.card.call.service}/${Tokens.callPicked}${tray.search !== "" ? "/search/" + encodeURIComponent(tray.search) : ""}` : ""
    }

    Column {
        width: tray.width
        topPadding: Tokens.pad
        bottomPadding: Tokens.pad - Tokens.callInset
        Fade {
            current: tray.which === "reacting"
            width: parent.width
            height: current ? reactions.height : 0
            ReactionRow {
                id: reactions
                anchors.horizontalCenter: parent.horizontalCenter
                more: false
                onPicked: emoji => {
                    tray.card.act("inbox.call_react", { emoji: emoji }, false)
                    tray.close()
                }
            }
        }
        Fade {
            current: tray.which === "adding"
            width: parent.width
            height: current ? adding.height : 0
            Column {
                id: adding
                width: parent.width
                spacing: Tokens.chatMarkGap
                Field {
                    id: field
                    width: parent.width
                    kind: "search"
                    placeholder: "Add someone to the call"
                    onTextChanged: settle.restart()
                    onKeyPressed: event => {
                        if (event.key === Qt.Key_Escape) {
                            tray.close()
                            event.accepted = true
                        }
                    }
                }
                ScrollBox {
                    width: parent.width
                    maxHeight: Tokens.callPickerHeight
                    ChatRows {
                        rows: tray.people
                        onPicked: chat => {
                            tray.card.act("inbox.call_add", { chat: chat.chat }, false)
                            tray.close()
                        }
                    }
                }
            }
        }
    }
}
