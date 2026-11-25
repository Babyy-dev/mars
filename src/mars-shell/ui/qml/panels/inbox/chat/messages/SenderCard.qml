pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: card

    required property var message
    required property ChatView chatView

    readonly property string name: message.who ?? message.name ?? ""

    topPadding: Tokens.messageRunGap
    bottomPadding: Tokens.messageRunGap
    leftPadding: Tokens.menuPad
    rightPadding: Tokens.menuPad
    spacing: Tokens.pad

    Avatar {
        anchors.verticalCenter: naming.verticalCenter
        size: Tokens.faceM
        name: card.name
        picture: card.message.avatar ?? ""
        ink: card.chatView.inkOf(card.message)
    }
    NameLine {
        id: naming
        anchors.verticalCenter: parent.verticalCenter
        room: Tokens.messageInfoWidth
        width: naturalWidth
        text: card.name
        words.role: "strong"
        emoji: card.message.sender_emoji ?? ""
        picture: card.message.sender_emoji_file ?? ""
        org: card.message.org ?? ""
    }
}
