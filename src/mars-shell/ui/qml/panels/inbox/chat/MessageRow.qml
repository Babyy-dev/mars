pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: messageRow

    required property var message
    required property ChatView chatView
    property bool lit: false
    property bool held: false

    readonly property bool mine: !!message.me
    readonly property bool run: !!message.run
    readonly property bool face: chatView.group && !mine
    readonly property string messageId: message.id ?? ""
    readonly property bool ours: messageId.startsWith("call-") || messageId.startsWith("sending-")
    readonly property bool answerable: message.kind !== "deleted" && !ours
    readonly property bool listed: !!message.opens
    readonly property string inChatLine: chatView.inReplies || listed ? "" : message.in_chat_rich || message.in_chat_line || ""
    readonly property var repliesSummary: chatView.inReplies ? null : message.replies ?? null
    readonly property real sideRoom: width - (face ? Tokens.messageFace + Tokens.messageFaceGap : 0)

    implicitHeight: (run ? Tokens.messageRunGap : Tokens.messageGap) + body.height

    function openMenu(at: Item, x: real, y: real, link: string): void {
        chatView.messageMenu.openAt(message, messageRow, at, x, y, link)
    }

    HoverHandler { id: hover }
    TapHandler {
        enabled: messageRow.listed
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: messageRow.chatView.openListed(messageRow.message)
    }

    Row {
        id: body
        y: messageRow.run ? Tokens.messageRunGap : Tokens.messageGap
        x: messageRow.mine ? messageRow.width - width : 0
        layoutDirection: messageRow.mine ? Qt.RightToLeft : Qt.LeftToRight

        Item {
            visible: messageRow.face
            width: Tokens.messageFace + Tokens.messageFaceGap
            height: Tokens.messageFace
            Avatar {
                visible: !messageRow.run
                size: Tokens.messageFace
                name: messageRow.message.who ?? messageRow.message.name ?? ""
                picture: messageRow.message.avatar ?? ""
                ink: messageRow.chatView.inkOf(messageRow.message)
            }
        }
        Column {
            id: side
            spacing: Tokens.chatMarkGap
            BubbleNote {
                visible: messageRow.listed
                maxWidth: messageRow.sideRoom
                heading: messageRow.message.origin_name ?? ""
                words: messageRow.message.activity_line || messageRow.message.goes || ""
                tip: messageRow.message.opens?.parent ? "Open the replies" : "Open it in its chat"
                tappable: false
            }
            BubbleNote {
                visible: messageRow.inChatLine !== ""
                maxWidth: messageRow.sideRoom
                glyph: Tokens.glyphReply
                words: messageRow.inChatLine
                tip: "Open the replies"
                onClicked: messageRow.chatView.openReplies(messageRow.message)
            }
            MessageContent {
                id: messageContent
                message: messageRow.message
                chatView: messageRow.chatView
                lit: messageRow.lit
                answerable: messageRow.answerable
                onMenuAsked: (at, x, y, link) => messageRow.openMenu(at, x, y, link)
            }
            MessageKeys {
                visible: (messageRow.message.buttons ?? []).length > 0
                width: messageContent.width
                keys: messageRow.message.buttons ?? []
                onPressed: (row, column) => messageRow.chatView.press(messageRow.message, row, column)
            }
            RepliesStrip {
                visible: messageRow.repliesSummary !== null
                maxWidth: messageRow.sideRoom
                people: messageRow.repliesSummary?.people ?? []
                count: messageRow.repliesSummary?.count ?? 0
                last: messageRow.repliesSummary?.last_at ? `Last reply ${Format.since(messageRow.repliesSummary.last_at)}` : ""
                unread: !!messageRow.repliesSummary?.unread
                onOpened: messageRow.chatView.openReplies(messageRow.message)
            }
        }
        RowActs {
            id: acts
            anchors.verticalCenter: side.verticalCenter
            shown: hover.hovered || messageRow.held
            Button {
                id: replyButton
                visible: messageRow.answerable
                kind: "icon"
                glyph: Tokens.glyphReply
                activeFocusOnTab: false
                onClicked: messageRow.chatView.repliesOffered ? messageRow.chatView.openReplies(messageRow.message)
                                                              : messageRow.chatView.reply(messageRow.message)
                HoverHandler {
                    onHoveredChanged: hovered ? Tip.hover(replyButton, messageRow.chatView.repliesOffered ? "Reply in thread" : "Reply")
                                              : Tip.leave(replyButton)
                }
            }
            Button {
                id: reactButton
                visible: messageRow.answerable
                kind: "icon"
                glyph: Tokens.glyphReact
                activeFocusOnTab: false
                onClicked: messageRow.chatView.messageMenu.react(messageRow.message, messageRow, messageContent)
                HoverHandler { onHoveredChanged: hovered ? Tip.hover(reactButton, "React") : Tip.leave(reactButton) }
            }
            Button {
                id: moreButton
                kind: "icon"
                glyph: Tokens.glyphMore
                activeFocusOnTab: false
                onClicked: messageRow.chatView.messageMenu.openUnder(messageRow.message, messageRow, moreButton)
                HoverHandler { onHoveredChanged: hovered ? Tip.hover(moreButton, "More") : Tip.leave(moreButton) }
            }
        }
    }
}
