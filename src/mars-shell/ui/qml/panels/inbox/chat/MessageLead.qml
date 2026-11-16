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
    implicitWidth: shown ? Math.max(who.implicitWidth, quote.implicitWidth) + 2 * bubble.side : 0
    implicitHeight: shown ? bubble.implicitHeight + (apart ? Tokens.chatMarkGap : 0) : 0

    MessageBubble {
        id: bubble
        width: lead.width
        mine: !!lead.message.me
        flush: !lead.apart
        contentWidth: lead.width - 2 * side
        Txt {
            id: who
            visible: lead.named
            width: parent.width
            role: "strong"
            text: lead.message.who ?? lead.message.name ?? ""
            elide: Text.ElideRight
            font.pixelSize: Tokens.secondary
            color: lead.chatView.inkOf(lead.message)
        }
        QuoteLine {
            id: quote
            visible: lead.quoted !== ""
            width: parent.width
            text: lead.quoted.split(/\s+/).join(" ").trim()
        }
    }
}
