pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: panel

    required property ChatView chatView
    property string chat
    property string parentId
    readonly property bool shown: pane.shown
    readonly property bool needed: pane.shown || pane.moving
    readonly property var head: repliesHead.data
    readonly property bool following: !!head.following
    readonly property ChatView replies: conversation.item as ChatView

    width: chatView.narrow ? chatView.width : Tokens.repliesWidth
    visible: needed

    function open(chatId: string, parentId: string): void {
        chat = chatId
        panel.parentId = parentId
        if (replies) {
            replies.chatId = ""
            replies.service = chatView.service
            replies.parentId = parentId
            replies.chatId = chatId
        } else {
            conversation.setSource(Qt.resolvedUrl("ChatView.qml"), {
                service: chatView.service, chatId: chatId, parentId: parentId, narrow: chatView.narrow,
                compact: true, host: chatView, viewerHost: chatView.viewerHost
            })
        }
        pane.open()
        Qt.callLater(focusField)
    }
    function close(): bool {
        if (!pane.close())
            return false
        chatView.focusField()
        return true
    }
    function focusField(): void {
        if (replies)
            replies.focusField()
    }
    function follow(on: bool): void {
        chatView.act("follow", { chat: chat, parent: parentId, on: on }, null, null)
    }

    onNeededChanged: {
        if (needed || !replies)
            return
        replies.chatId = ""
    }

    Topic {
        id: repliesHead
        name: panel.shown && panel.parentId !== "" ? `inbox.replies_head/${panel.chatView.service}/${panel.chat}/${panel.parentId}` : ""
    }

    SidePane {
        id: pane
        width: panel.width
        height: panel.height
        title: "Replies"
        line: panel.head.chat_name ?? ""
        trail: Component {
            Button {
                visible: panel.head.following !== undefined
                kind: "plain"
                filled: !panel.following
                text: panel.following ? "Unfollow" : "Follow"
                onClicked: panel.follow(!panel.following)
            }
        }
        onCloseAsked: panel.close()
        Loader {
            id: conversation
            x: Tokens.cardPad
            width: pane.bodyWidth - 2 * Tokens.cardPad
            height: pane.bodyHeight - Tokens.cardPad
        }
    }
}
