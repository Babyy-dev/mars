pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: side

    property string title
    property string line
    property Component trail: null
    property bool shown: false
    default property alias content: body.data
    readonly property bool moving: card.moving
    readonly property real bodyWidth: body.width
    readonly property real bodyHeight: body.height
    readonly property real originY: 0.3
    readonly property real shrink: 0.94
    signal closeAsked()

    visible: shown || card.moving

    function open(): void {
        if (shown)
            return
        shown = true
        card.enter()
    }
    function close(): bool {
        if (!shown)
            return false
        shown = false
        card.leave()
        return true
    }

    Presence {
        id: card
        width: side.width
        height: side.height
        origin: Qt.point(1, side.originY)
        shrink: side.shrink
        Glass {
            width: card.width - Tokens.pad
            height: card.height - Tokens.pad - Tokens.cardPad
            y: Tokens.pad
            corner: Tokens.card
            ground: Tokens.stickyAlpha
            Item {
                id: head
                width: parent.width
                height: Tokens.navHeight
                Row {
                    x: Tokens.cardPad
                    width: trail.x - x - Tokens.controlGap
                    height: parent.height
                    spacing: Tokens.gap
                    Txt {
                        id: titleText
                        height: parent.height
                        role: "title"
                        text: side.title
                    }
                    Txt {
                        visible: side.line !== ""
                        width: Math.min(implicitWidth, parent.width - titleText.width - parent.spacing)
                        height: parent.height
                        role: "sub"
                        elide: Text.ElideRight
                        text: side.line
                    }
                }
                Row {
                    id: trail
                    anchors.right: parent.right
                    anchors.rightMargin: Tokens.pad
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: Tokens.controlGap
                    Loader {
                        anchors.verticalCenter: parent.verticalCenter
                        active: side.trail !== null
                        sourceComponent: side.trail
                    }
                    Button {
                        id: close
                        anchors.verticalCenter: parent.verticalCenter
                        kind: "icon"
                        glyph: Tokens.glyphClose
                        activeFocusOnTab: false
                        onClicked: side.closeAsked()
                        HoverHandler { onHoveredChanged: hovered ? Tip.hover(close, "Close (Escape)") : Tip.leave(close) }
                    }
                }
            }
            Item {
                id: body
                y: head.height
                width: parent.width
                height: parent.height - y
            }
        }
    }
}
