pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: swatch

    property color colour: Theme.alpha(Theme.fg, Tokens.fill)
    property color outline: "transparent"
    property string text
    property bool chosen: false
    property bool busy: false
    property string tip
    signal picked()

    readonly property bool labelled: text !== ""
    readonly property real padX: 10
    readonly property bool outlined: outline.a > 0
    readonly property real outlineWidth: 3
    readonly property color ringColour: labelled || outlined ? Theme.accent : colour

    pressed: tap.pressed
    activeFocusOnTab: true
    Keys.onPressed: event => {
        if (ListKeys.activates(event)) {
            event.accepted = true
            swatch.picked()
        }
    }
    implicitWidth: labelled ? label.implicitWidth + 2 * padX : Tokens.swatch
    implicitHeight: Tokens.swatch

    RoundedBox {
        id: disc
        width: swatch.width
        height: swatch.height
        radius: height / 2
        color: swatch.colour
        border.width: swatch.outlined ? swatch.outlineWidth : 1
        border.color: swatch.outlined ? swatch.outline : Theme.alpha(Theme.fgBright, Tokens.divider)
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
    ChosenRing {
        corner: swatch.height / 2
        chosen: swatch.chosen
        hovered: hover.hovered
        tint: swatch.ringColour
    }
    FocusRing {
        visible: swatch.activeFocus && !swatch.chosen
        around: disc
        cornerRadius: disc.radius
    }

    Pending { id: waiting; active: swatch.busy }
    TipHover {
        id: hover
        parent: swatch.hits
        text: swatch.tip
        cursorShape: Qt.PointingHandCursor
    }
    TapHandler { id: tap; parent: swatch.hits; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: swatch.picked() }
}
