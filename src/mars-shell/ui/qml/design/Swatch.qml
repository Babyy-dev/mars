pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: swatch

    property color colour: Theme.alpha(Theme.fg, Tokens.fill)
    property string text
    property bool chosen: false
    property bool busy: false
    property string tip
    signal picked()

    readonly property bool labelled: text !== ""
    readonly property real padX: 10
    readonly property color ringColour: labelled ? Theme.accent : colour

    pressed: tap.pressed
    activeFocusOnTab: true
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            event.accepted = true
            swatch.picked()
        }
    }
    implicitWidth: labelled ? label.implicitWidth + 2 * padX : Tokens.swatch
    implicitHeight: Tokens.swatch

    Rectangle {
        id: disc
        width: swatch.width
        height: swatch.height
        radius: height / 2
        color: swatch.colour
        border.width: 1
        border.color: Theme.alpha(Theme.fgBright, Tokens.divider)
        Txt {
            id: label
            visible: swatch.labelled
            anchors.centerIn: parent
            size: Tokens.secondary
            font.weight: Font.Medium
            text: swatch.text
        }
        Spinner {
            anchors.centerIn: parent
            visible: waiting.shown && !swatch.labelled
            spinning: visible
            color: Theme.bg
        }
    }
    Rectangle {
        readonly property real reach: Tokens.chosenRing + Tokens.chosenRingGap
        x: -reach
        y: -reach
        width: swatch.width + 2 * reach
        height: swatch.height + 2 * reach
        radius: height / 2
        color: "transparent"
        border.width: Tokens.chosenRing
        border.color: swatch.chosen ? swatch.ringColour : hover.hovered ? Theme.alpha(Theme.fg, Tokens.quietAlpha) : Theme.alpha(Theme.fg, 0)
        Behavior on border.color { ColorAnimation { duration: Tokens.stateMs } }
    }
    FocusRing {
        visible: swatch.activeFocus && !swatch.chosen
        around: disc
        cornerRadius: disc.radius
    }

    Pending { id: waiting; active: swatch.busy }
    HoverHandler {
        id: hover
        cursorShape: Qt.PointingHandCursor
        onHoveredChanged: if (swatch.tip !== "") hovered ? Tip.hover(swatch, swatch.tip) : Tip.leave(swatch)
    }
    TapHandler { id: tap; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: swatch.picked() }
}
