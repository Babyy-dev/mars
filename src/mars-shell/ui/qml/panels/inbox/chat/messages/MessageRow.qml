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
    readonly property bool selecting: chatView.selecting
    readonly property bool pickable: chatView.selectable(message)
    readonly property bool picked: !!chatView.selected[messageId]
    readonly property real checkSize: 22
    readonly property real leadRoom: selecting ? checkSize + Tokens.messageFaceGap : 0
    readonly property string inChatLine: chatView.inReplies || listed ? "" : message.in_chat_rich || message.in_chat_line || ""
    readonly property var repliesSummary: chatView.inReplies ? null : message.replies ?? null
    readonly property real sideRoom: width - leadRoom - (face ? Tokens.faceS + Tokens.messageFaceGap : 0)

    implicitHeight: (run ? Tokens.messageRunGap : Tokens.messageGap) + body.height

    function openMenu(at: Item, x: real, y: real, link: string): void {
        chatView.messageMenu.openAt(message, messageRow, at, x, y, link)
    }

    HoverHandler { id: hover }
    TapHandler {
        enabled: messageRow.listed && !messageRow.selecting
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: messageRow.chatView.openListed(messageRow.message)
    }

    ChoiceTint {
        anchors.fill: parent
        chosen: messageRow.picked
        hovered: messageRow.selecting && messageRow.pickable && hover.hovered
    }

    RoundCheck {
        x: (messageRow.checkSize - width) / 2
        anchors.verticalCenter: body.verticalCenter
        visible: messageRow.selecting && messageRow.pickable
        chosen: messageRow.picked
    }

    Row {
        id: body
        y: messageRow.run ? Tokens.messageRunGap : Tokens.messageGap
        x: messageRow.leadRoom + (messageRow.mine ? messageRow.width - messageRow.leadRoom - width : 0)
        layoutDirection: messageRow.mine ? Qt.RightToLeft : Qt.LeftToRight

        Item {
            visible: messageRow.face
            width: Tokens.faceS + Tokens.messageFaceGap
            height: Tokens.faceS
            Avatar {
                id: avatar
                visible: !messageRow.run
                size: Tokens.faceS
                name: messageRow.message.who ?? messageRow.message.name ?? ""
                picture: messageRow.message.avatar ?? ""
                ink: messageRow.chatView.inkOf(messageRow.message)

                readonly property bool sendable: messageRow.chatView.messageMenu.sendable(messageRow.message)
                HoverHandler {
                    enabled: avatar.sendable && !messageRow.selecting
                    cursorShape: Qt.PointingHandCursor
                }
                TapHandler {
                    enabled: avatar.sendable && !messageRow.selecting
                    gesturePolicy: TapHandler.ReleaseWithinBounds
                    onTapped: messageRow.chatView.messageMenu.openSender(messageRow.message, avatar)
                }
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
                floor: messageContent.width
                room: Math.min(messageRow.sideRoom, messageContent.maxWidth + 2 * messageContent.side)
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
            shown: !messageRow.selecting && (hover.hovered || messageRow.held)
            Button {
                id: replyButton
                visible: messageRow.answerable
                kind: "icon"
                glyph: Tokens.glyphReply
                activeFocusOnTab: false
                onClicked: messageRow.chatView.repliesOffered ? messageRow.chatView.openReplies(messageRow.message)
                                                              : messageRow.chatView.reply(messageRow.message)
                tip: messageRow.chatView.repliesOffered ? "Reply in thread" : "Reply"
            }
            Button {
                id: reactButton
                visible: messageRow.answerable
                kind: "icon"
                glyph: Tokens.glyphReact
                activeFocusOnTab: false
                onClicked: messageRow.chatView.messageMenu.react(messageRow.message, messageRow, messageContent)
                tip: "React"
            }
            Button {
                id: moreButton
                kind: "icon"
                glyph: Tokens.glyphMore
                activeFocusOnTab: false
                onClicked: messageRow.chatView.messageMenu.openUnder(messageRow.message, messageRow, moreButton)
                tip: "More"
            }
        }
    }

    MouseArea {
        anchors.fill: parent
        enabled: messageRow.selecting
        onClicked: messageRow.chatView.toggleSelected(messageRow.message)
    }
}
