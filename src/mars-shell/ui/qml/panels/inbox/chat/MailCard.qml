pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: card

    required property var message
    required property int index
    required property ChatView chatView
    property bool lit: false
    property bool bodyMade: false

    readonly property string messageId: message.id ?? ""
    readonly property bool open: chatView.mailFolds.shownOpen(messageId, index)

    implicitHeight: Tokens.mailGap + bubble.height

    function openMenu(at: Item, x: real, y: real): void {
        const link = open ? (body.item as MailBody)?.linkUnder(at, x, y) ?? "" : ""
        chatView.messageMenu.openAt(message, card, at, x, y, link)
    }

    onOpenChanged: if (open) bodyMade = true
    Component.onCompleted: {
        bodyMade = open
        if (open)
            chatView.mailFolds.choose(messageId, true)
    }

    HoverHandler { id: hover }

    MessageBubble {
        id: bubble
        y: Tokens.mailGap
        width: card.width
        roomy: true
        lit: card.lit
        hovered: hover.hovered && !card.open
        contentWidth: width - 2 * side

        MailHead {
            width: bubble.contentWidth
            message: card.message
            chatView: card.chatView
            open: card.open
            hovered: hover.hovered
            onToggled: card.chatView.mailFolds.choose(card.messageId, !card.open)
            onMenuAsked: button => card.chatView.messageMenu.openUnder(card.message, card, button)
        }
        Grow {
            width: bubble.contentWidth
            open: card.open
            Loader {
                id: body
                width: parent.width
                active: card.bodyMade
                sourceComponent: MailBody {
                    message: card.message
                    chatView: card.chatView
                }
            }
        }
    }

    HoverHandler { enabled: !card.open; cursorShape: Qt.PointingHandCursor }
    TapHandler {
        enabled: !card.open
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: card.chatView.mailFolds.choose(card.messageId, true)
    }
    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        acceptedButtons: Qt.RightButton
        onTapped: (point, button) => card.openMenu(card, point.position.x, point.position.y)
    }
    TapHandler {
        id: longPress
        acceptedDevices: PointerDevice.TouchScreen
        onLongPressed: card.openMenu(card, longPress.point.position.x, longPress.point.position.y)
    }
}
