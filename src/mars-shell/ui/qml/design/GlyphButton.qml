pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: button

    property string glyph
    property int glyphSize: Tokens.glyph
    property real glyphAlpha: 1
    property real corner: Tokens.pill
    property bool on: false
    property string tip
    signal clicked()

    readonly property real faded: Tokens.quietAlpha
    readonly property int dartPx: 6
    readonly property real popFrom: 0.72

    pressed: tap.pressed
    implicitWidth: Tokens.iconButton
    implicitHeight: Tokens.iconButton

    function dart(direction: int): void { mark.dart(direction, dartPx) }
    function pop(): void { mark.pop(popFrom) }
    function settleGlyph(): void { mark.settle() }

    Rectangle {
        id: body
        width: button.width
        height: button.height
        radius: Math.min(button.corner, height / 2)
        color: button.on ? Theme.fg
             : tap.pressed ? Theme.alpha(Theme.fg, Tokens.selected)
             : hover.hovered && button.enabled ? Theme.alpha(Theme.fg, Tokens.hoverBare)
             : Theme.alpha(Theme.fg, 0)
        Behavior on color { ColorAnimation { duration: Tokens.stateMs } }

        Nudge {
            id: mark
            anchors.centerIn: parent
            Glyph {
                text: button.glyph
                font.pixelSize: button.glyphSize
                color: button.on ? Theme.bg : Theme.alpha(Theme.fg, button.enabled ? button.glyphAlpha : button.faded)
                Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
            }
        }

        HoverHandler {
            id: hover
            cursorShape: Qt.PointingHandCursor
            onHoveredChanged: if (button.tip !== "") hovered ? Tip.hover(button, button.tip) : Tip.leave(button)
        }
        TapHandler {
            id: tap
            enabled: button.enabled
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: button.clicked()
        }
    }
}
