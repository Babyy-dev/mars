pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: button

    property bool shown: true
    property bool busy: false
    property bool playing: false
    property bool onBubble: false
    property int diameter: 22
    property string tip: playing ? "Pause" : "Play"
    signal clicked()

    readonly property real glyphShare: 0.64
    readonly property int glyphPx: Math.round(diameter * glyphShare)
    readonly property real popFrom: 0.72
    readonly property real restFill: Tokens.fill + (onBubble ? Tokens.hover : 0)
    readonly property real restGlyph: onBubble ? 1 : Tokens.buttonGlyphAlpha

    function play(): void {
        mark.pop(popFrom)
        clicked()
    }

    pressed: tap.pressed
    implicitWidth: diameter
    implicitHeight: diameter
    activeFocusOnTab: shown
    Accessible.role: Accessible.Button
    Accessible.name: button.tip
    Accessible.onPressAction: button.play()
    Keys.onPressed: event => {
        if (ListKeys.activates(event)) {
            event.accepted = true
            button.play()
        }
    }

    RoundedBox {
        id: disc
        visible: button.shown
        width: button.width
        height: button.height
        radius: width / 2
        color: tap.pressed ? Theme.alpha(Theme.fg, button.restFill + Tokens.selected)
             : hover.hovered ? Theme.alpha(Theme.fg, button.restFill + Tokens.hover)
             : Theme.alpha(Theme.fg, button.restFill)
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
                text: button.playing ? Tokens.glyphPause : Tokens.glyphPlay
                font.pixelSize: button.glyphPx
                color: Theme.alpha(Theme.fg, hover.hovered || tap.pressed ? 1 : button.restGlyph)
                Behavior on color { ColorAnimation { duration: Tokens.stateMs } }
            }
            Spinner {
                x: (disc.width - width) / 2
                y: (disc.height - height) / 2
                visible: waiting.shown
                spinning: waiting.shown
            }
        }

        TipHover {
            parent: button.hits
            enabled: button.shown
            id: hover
            text: button.tip
            cursorShape: Qt.PointingHandCursor
        }
        TapHandler {
            parent: button.hits
            enabled: button.shown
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
