pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: typing

    implicitHeight: Tokens.messageGap + bubble.implicitHeight

    MessageBubble {
        id: bubble
        y: Tokens.messageGap
        contentWidth: dots.implicitWidth
        DotsLoader {
            id: dots
            small: true
            color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
        }
    }
}
