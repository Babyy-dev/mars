pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: reactions

    property bool more: true
    signal picked(string emoji)
    signal moreAsked()

    readonly property var usual: ["👍", "❤️", "😂", "😮", "😢", "🙏"]
    readonly property real key: 34
    readonly property real emoji: 20
    readonly property real hoverLift: 1.2
    readonly property real plusSize: Tokens.body + 2

    function popIn(): void { wave.run() }

    spacing: 2

    PopIn { id: wave; row: reactions }

    Repeater {
        model: reactions.usual
        delegate: Nudge {
            id: emojiKey
            required property string modelData
            width: reactions.key
            height: reactions.key
            lift: reactions.hoverLift
            hovered: hover.hovered
            pressed: tap.pressed
            Tint {
                anchors.fill: parent
                radius: width / 2
                level: hover.hovered ? Tokens.hoverBare : 0
            }
            Text {
                anchors.centerIn: parent
                text: emojiKey.modelData
                font.family: Tokens.fontEmoji
                font.pixelSize: Math.round(reactions.emoji * Tokens.emojiScale)
                renderType: Text.NativeRendering
            }
            HoverHandler { id: hover; cursorShape: Qt.PointingHandCursor }
            TapHandler {
                id: tap
                gesturePolicy: TapHandler.ReleaseWithinBounds
                onTapped: reactions.picked(emojiKey.modelData)
            }
        }
    }
    Nudge {
        id: plus
        visible: reactions.more
        width: reactions.key
        height: reactions.key
        hovered: plusHover.hovered
        pressed: plusTap.pressed
        Tint {
            anchors.fill: parent
            radius: width / 2
            level: Tokens.fill + (plusHover.hovered ? Tokens.hover : 0)
        }
        Glyph {
            anchors.centerIn: parent
            text: Tokens.glyphPlus
            color: Theme.fg
            font.pixelSize: reactions.plusSize
        }
        HoverHandler {
            id: plusHover
            cursorShape: Qt.PointingHandCursor
            onHoveredChanged: hovered ? Tip.hover(plus, "Any emoji") : Tip.leave(plus)
        }
        TapHandler {
            id: plusTap
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: reactions.moreAsked()
        }
    }
}
