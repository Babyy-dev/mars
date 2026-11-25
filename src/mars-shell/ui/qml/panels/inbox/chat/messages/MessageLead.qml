pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: lead

    required property var message
    required property ChatView chatView
    property bool named: false
    property bool apart: false

    readonly property string quoted: message.quoted ?? ""
    readonly property bool shown: named || quoted !== ""

    visible: shown
    implicitWidth: shown ? Math.max(nameLine.naturalWidth, quote.implicitWidth) + 2 * bubble.side : 0
    implicitHeight: shown ? bubble.implicitHeight + (apart ? Tokens.chatMarkGap : 0) : 0

    MessageBubble {
        id: bubble
        width: lead.width
        mine: !!lead.message.me
        flush: !lead.apart
        contentWidth: lead.width - 2 * side
        NameLine {
            id: nameLine
            visible: lead.named
            width: parent.width
            words.role: "strong"
            words.size: Tokens.secondary
            words.color: lead.chatView.inkOf(lead.message)
            emojiSize: Tokens.secondary
            text: lead.message.who ?? lead.message.name ?? ""
            emoji: lead.message.sender_emoji ?? ""
            picture: lead.message.sender_emoji_file ?? ""
            org: lead.message.org ?? ""

            readonly property bool sendable: lead.chatView.messageMenu.sendable(lead.message)
            HoverHandler {
                enabled: nameLine.sendable
                cursorShape: Qt.PointingHandCursor
            }
            TapHandler {
                enabled: nameLine.sendable
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: lead.chatView.messageMenu.openSender(lead.message, nameLine)
            }
        }
        QuoteLine {
            id: quote
            visible: lead.quoted !== ""
            width: parent.width
            text: lead.quoted.split(/\s+/).join(" ").trim()
            pickable: (lead.message.quoted_id ?? "") !== ""
            onPicked: lead.chatView.seek(lead.message.quoted_id, 0)
        }
    }
}
