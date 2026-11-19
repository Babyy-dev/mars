pragma ComponentBehavior: Bound
import QtQuick

Popover {
    id: peek
    name: "inbox"
    end: true
    contentReady: shownChats.ready && askedChat === null

    readonly property var overview: overviewTopic.data
    readonly property var chats: shownChats.list.filter(row => row.type === "chat")
    readonly property bool hasMore: shownChats.list.some(row => row.type === "more")
    property int limit: Tokens.inboxPeekPage
    property var openChat: null
    property var askedChat: null

    function pick(chat: var, slide: bool): void {
        const opens = chat.opens ?? null
        openChat = opens ? { service: chat.service, chat: opens.chat || chat.chat, name: chat.name ?? "" } : chat
        askedChat = null
        if (slide)
            pages.go("thread")
        else
            pages.jump("thread")
        thread.focusField()
        if (opens?.parent)
            thread.openRepliesIn(openChat.chat, opens.parent)
        else if (opens?.message)
            thread.seek(opens.message, chat.ts ?? 0)
    }
    function goAskedChat(words: var): void {
        if (words.length < 2)
            return
        askedChat = { service: words[0], chat: words[1], name: "", replies: words[2] === "replies" ? words[3] ?? "" : "" }
        pickAskedChatOnceHere()
    }
    function pickAskedChatOnceHere(): void {
        if (!askedChat || !askedChatState.ready)
            return
        if (askedChatState.data.missing) {
            askedChat = null
            toList()
            return
        }
        if (askedChatState.data.loading !== false)
            return
        const asked = askedChat
        pick(asked, false)
        if (asked.replies !== "")
            thread.openRepliesIn(asked.chat, asked.replies)
    }
    function back(): void {
        pages.go("main")
        openChat = null
        thread.focus = false
    }
    function toList(): void {
        pages.jump("main")
        openChat = null
        thread.focus = false
    }
    function showAsked(): void {
        if (chatsTopic.name === "" || chatsTopic.ready)
            shownChats.name = chatsTopic.name
    }
    function showMore(): void {
        if (chatsTopic.ready)
            limit += Tokens.inboxPeekPage
    }
    function openWindow(words: var): void {
        close()
        Shell.dispatch("open", "messages", words)
    }

    onOpening: words => {
        limit = Tokens.inboxPeekPage
        list.toTop()
        toList()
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
    Topic {
        id: chatsTopic
        name: peek.inUse ? `inbox.chats/peek/${peek.limit}` : ""
        onChanged: peek.showAsked()
        onListChanged: peek.showAsked()
    }
    Topic { id: shownChats }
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
                        trail: Component {
                            Button {
                                objectName: "inbox.open"
                                kind: "plain"
                                text: "Open Inbox"
                                onClicked: peek.openWindow([])
                            }
                        }
                    }
                    ScrollBox {
                        id: list
                        objectName: "inbox.peek.chats"
                        width: parent.width
                        visible: peek.chats.length > 0
                        maxHeight: Tokens.inboxPeekListHeight
                        ChatRows {
                            rows: shownChats.rows
                            drafts: thread.drafts
                            onPicked: chat => peek.pick(chat, true)
                            onMenuAsked: (chat, row, x, y) => chatMenu.offer(chat, row, x, y)
                        }
                        Connections {
                            target: list.flick
                            function onContentYChanged(): void {
                                const flick = list.flick
                                if (peek.hasMore && flick.contentY > flick.contentHeight - flick.height - Tokens.inboxMoreReach)
                                    peek.showMore()
                            }
                        }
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
