pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: button

    property bool shown: true
    property bool busy: false
    property string tip: "Play"
    signal clicked()

    readonly property int diameter: 22
    readonly property int glyphPx: 14
    readonly property real popFrom: 0.72

    function play(): void {
        mark.pop(popFrom)
        clicked()
    }

    pressed: tap.pressed
    implicitWidth: diameter
    implicitHeight: diameter
    activeFocusOnTab: shown
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            event.accepted = true
            button.play()
        }
    }

    onTipChanged: if (hover.hovered) Tip.hover(button, tip)

    Rectangle {
        id: disc
        visible: button.shown
        width: button.width
        height: button.height
        radius: width / 2
        color: tap.pressed ? Theme.alpha(Theme.fg, Tokens.fill + Tokens.selected)
             : hover.hovered ? Theme.alpha(Theme.fg, Tokens.fill + Tokens.hover)
             : Theme.alpha(Theme.fg, Tokens.fill)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }

        Nudge {
            id: mark
            width: disc.width
            height: disc.height
            Glyph {
                width: disc.width
                height: disc.height
                horizontalAlignment: Text.AlignHCenter
                verticalAlignment: Text.AlignVCenter
                visible: !waiting.shown
                text: Tokens.glyphPlay
                font.pixelSize: button.glyphPx
                color: Theme.alpha(Theme.fg, hover.hovered || tap.pressed ? 1 : Tokens.buttonGlyphAlpha)
                Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
            }
            Spinner {
                x: (disc.width - width) / 2
                y: (disc.height - height) / 2
                visible: waiting.shown
                spinning: waiting.shown
            }
        }

        HoverHandler {
            id: hover
            cursorShape: Qt.PointingHandCursor
            onHoveredChanged: hovered ? Tip.hover(button, button.tip) : Tip.leave(button)
        }
        TapHandler {
            id: tap
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: button.play()
        }
    }

    FocusRing {
        visible: button.activeFocus
        around: disc
        cornerRadius: disc.radius
    }

    Pending { id: waiting; active: button.busy }
}
