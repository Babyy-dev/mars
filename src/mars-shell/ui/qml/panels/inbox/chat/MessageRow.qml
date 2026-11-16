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

    implicitHeight: (run ? Tokens.messageRunGap : Tokens.messageGap) + body.height

    function openMenu(at: Item, x: real, y: real): void {
        chatView.messageMenu.openAt(message, messageRow, at, x, y)
    }

    HoverHandler { id: hover }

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
            MessageContent {
                id: messageContent
                message: messageRow.message
                chatView: messageRow.chatView
                lit: messageRow.lit
                answerable: messageRow.answerable
                onMenuAsked: (at, x, y) => messageRow.openMenu(at, x, y)
            }
            MessageKeys {
                visible: (messageRow.message.buttons ?? []).length > 0
                width: messageContent.width
                keys: messageRow.message.buttons ?? []
                onPressed: (row, column) => messageRow.chatView.press(messageRow.message, row, column)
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
                onClicked: messageRow.chatView.reply(messageRow.message)
                HoverHandler { onHoveredChanged: hovered ? Tip.hover(replyButton, "Reply") : Tip.leave(replyButton) }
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
