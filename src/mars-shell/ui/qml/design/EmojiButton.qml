pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: button

    property string emoji
    property string picture
    property string tip
    signal clicked()

    readonly property bool chosen: picture !== "" || emoji !== ""

    implicitWidth: Tokens.fieldHeight
    implicitHeight: Tokens.fieldHeight
    pressed: tap.pressed
    hovered: hover.hovered
    activeFocusOnTab: true
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            event.accepted = true
            button.clicked()
        }
    }

    onTipChanged: if (hover.hovered) Tip.hover(button, tip)

    Tint {
        id: ground
        anchors.fill: parent
        radius: Tokens.control
        level: Tokens.fill + (tap.pressed ? Tokens.selected : hover.hovered ? Tokens.hover : 0)
    }
    StatusEmoji {
        anchors.centerIn: parent
        size: Tokens.pickedEmoji
        emoji: button.emoji
        picture: button.picture
    }
    Glyph {
        visible: !button.chosen
        anchors.centerIn: parent
        text: Tokens.glyphReact
        color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
    }
    FocusRing {
        visible: button.activeFocus
        around: ground
        cornerRadius: ground.radius
    }
    HoverHandler {
        id: hover
        cursorShape: Qt.PointingHandCursor
        onHoveredChanged: hovered && button.tip !== "" ? Tip.hover(button, button.tip) : Tip.leave(button)
    }
    TapHandler {
        id: tap
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: button.clicked()
    }
}
