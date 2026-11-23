pragma ComponentBehavior: Bound
import QtQuick

ComposeStrip {
    id: picker

    required property ChatView chatView
    property string title
    property bool peopleOnly: false
    property var then: null
    property string query

    readonly property string view: query === "" ? `inbox.chats/${chatView.service}/${Tokens.forwardChats}`
                                               : `inbox.chats/${chatView.service}/${Tokens.forwardChats}/search/${encodeURIComponent(query)}`
    readonly property var chats: chatsTopic.list.filter(row => row.type === "chat" && !(peopleOnly && row.group))

    visible: then !== null
    height: visible ? implicitHeight : 0
    closeTip: peopleOnly ? "Don't share one" : "Don't forward it"
    onClosed: close()

    function ask(heading: string, people: bool, picked: var): void {
        title = heading
        peopleOnly = people
        then = picked
        field.clear()
        query = ""
        field.focusField()
    }
    function close(): bool {
        if (then === null)
            return false
        then = null
        chatView.focusField()
        return true
    }
    function pick(chat: var): void {
        const picked = then
        close()
        picked(chat)
    }

    Topic { id: chatsTopic; name: picker.visible ? picker.view : "" }
    Timer { id: settle; interval: Tokens.forwardSettleMs; onTriggered: picker.query = field.text.trim() }

    Column {
        width: parent.width
        spacing: Tokens.messageGap
        Txt {
            role: "sub"
            text: picker.title
        }
        Field {
            id: field
            kind: "search"
            width: parent.width
            placeholder: "Search"
            onEdited: settle.restart()
            onAccepted: if (picker.chats.length) picker.pick(picker.chats[0])
            onKeyPressed: event => {
                if (event.key === Qt.Key_Escape) {
                    picker.close()
                    event.accepted = true
                }
            }
        }
        ScrollBox {
            width: parent.width
            maxHeight: Tokens.forwardRowHeight * Tokens.suggestionRowsShown
            Repeater {
                model: picker.chats
                delegate: ChatRow {
                    required property var modelData
                    chat: modelData
                    onPicked: picker.pick(modelData)
                }
            }
        }
    }
}
