pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: peek
    name: "inbox"
    end: true
    contentReady: chatsTopic.ready && askedChat === null

    readonly property var overview: overviewTopic.data
    readonly property var rows: chatsTopic.list
    readonly property var chats: rows.filter(row => row.type === "chat")
    property var openChat: null
    property var askedChat: null

    function pick(chat: var, slide: bool): void {
        openChat = chat
        askedChat = null
        if (slide)
            pages.go("thread")
        else
            pages.jump("thread")
        thread.focusField()
    }
    function goAskedChat(words: var): void {
        if (words.length < 2)
            return
        askedChat = { service: words[0], chat: words[1], name: "", replies: words[2] === "replies" ? words[3] ?? "" : "" }
        pickAskedChatOnceHere()
    }
    function pickAskedChatOnceHere(): void {
        if (!askedChat || !askedChatState.ready || askedChatState.data.loading !== false)
            return
        const asked = askedChat
        pick(asked, false)
        if (asked.replies !== "")
            thread.openRepliesIn(asked.chat, asked.replies)
    }
    function back(): void {
        pages.go("main")
        openChat = null
    }
    function openWindow(words: var): void {
        close()
        Shell.dispatch("open", "messages", words)
    }

    onOpening: words => {
        pages.jump("main")
        openChat = null
        goAskedChat(words)
    }
    onAgain: words => goAskedChat(words)
    onClosing: askedChat = null
    onGone: openChat = null
    onKeyPressed: event => {
        if (pages.current === "thread") {
            if (event.key === Qt.Key_Escape) {
                if (!thread.stepBack())
                    back()
                event.accepted = true
            }
            return
        }
        let position = -1
        if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
            position = 0
        else if (event.key >= Qt.Key_1 && event.key <= Qt.Key_9)
            position = event.key - Qt.Key_1
        else
            return
        if (position < chats.length)
            pick(chats[position], true)
        event.accepted = true
    }

    Topic { id: overviewTopic; name: "inbox.overview" }
    Topic { id: chatsTopic; name: peek.inUse ? "inbox.chats/peek" : "" }
    Topic { id: openChatState; name: peek.openChat ? `inbox.chat/${peek.openChat.service}/${peek.openChat.chat}` : "" }
    Topic {
        id: askedChatState
        name: peek.askedChat ? `inbox.chat/${peek.askedChat.service}/${peek.askedChat.chat}` : ""
        onChanged: peek.pickAskedChatOnceHere()
    }
    ChatMenu { id: chatMenu }

    Glass {
        objectName: "inbox.peek"
        padded: true
        width: Tokens.inboxPeekWidth
        height: pages.implicitHeight + 2 * Tokens.pad + 2

        Pages {
            id: pages
            width: Tokens.inboxPeekWidth - 2 * Tokens.pad - 2
            backLabel: "Inbox"
            onBack: peek.back()

            Page {
                name: "main"
                Column {
                    width: parent.width
                    TitleHero {
                        title: "Inbox"
                        summary: peek.overview.summary ?? ""
                        trail: Component {
                            Button {
                                objectName: "inbox.open"
                                kind: "plain"
                                text: "Open Inbox"
                                onClicked: peek.openWindow([])
                            }
                        }
                    }
                    ChatRows {
                        visible: peek.chats.length > 0
                        rows: peek.chats
                        drafts: thread.drafts
                        onPicked: chat => peek.pick(chat, true)
                        onMenuAsked: (chat, row, x, y) => chatMenu.offer(chat, row, x, y)
                    }
                    EmptyState {
                        visible: peek.chats.length === 0
                        glyph: Tokens.glyphInbox
                        text: peek.overview.empty ?? ""
                        bottomPadding: Tokens.emptyAbove
                    }
                }
            }

            Page {
                name: "thread"
                title: openChatState.data.chat?.name ?? (peek.openChat?.name ?? "")
                ChatView {
                    id: thread
                    clip: true
                    width: parent.width
                    narrow: true
                    height: Tokens.inboxThreadHeight
                    service: peek.openChat ? peek.openChat.service : ""
                    chatId: peek.openChat ? peek.openChat.chat : ""
                    onClosed: peek.back()
                    onChatPicked: (service, chatId) => peek.pick({ service: service, chat: chatId }, false)
                    onMessagePicked: (service, chatId, messageId, ts) => {
                        peek.pick({ service: service, chat: chatId }, false)
                        thread.seek(messageId, ts)
                    }
                    onPhotoPicked: messageId => peek.openWindow([peek.openChat.service, peek.openChat.chat, messageId])
                }
            }
        }
    }
}
