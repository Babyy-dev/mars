pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: card

    required property string name
    required property var colors
    property bool chosen: false
    property bool busy: false
    signal picked()

    readonly property list<string> strip: ["accent", "accent_alt", "red", "orange", "yellow", "green", "teal", "purple"]
    readonly property real padX: 10
    readonly property real padTop: 9
    readonly property real padBottom: 10
    readonly property real stripHeight: 9
    readonly property real stripGap: 7
    readonly property real haloAlpha: 0.25

    function role(name: string): color { return colors[name] ?? "transparent" }

    pressed: tap.pressed
    activeFocusOnTab: true
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            event.accepted = true
            card.picked()
        }
    }
    implicitWidth: Tokens.schemeCardWidth
    implicitHeight: padTop + label.implicitHeight + stripGap + stripHeight + padBottom

    Rectangle {
        id: face
        width: card.width
        height: card.height
        radius: Tokens.control
        color: card.role("bg")
        border.width: card.chosen ? Tokens.chosenRing : 1
        border.color: card.chosen ? Theme.accent : Theme.alpha(Theme.fg, Tokens.divider)

        Txt {
            id: label
            x: card.padX
            y: card.padTop
            width: parent.width - 2 * card.padX - (waiting.shown ? spinner.width + card.padX / 2 : 0)
            font.weight: Font.DemiBold
            elide: Text.ElideRight
            color: card.role("fg")
            text: card.name
        }
        Spinner {
            id: spinner
            anchors.right: parent.right
            anchors.rightMargin: card.padX
            y: label.y + (label.height - height) / 2
            visible: waiting.shown
            spinning: waiting.shown
            color: card.role("fg")
        }
        Row {
            x: card.padX
            y: label.y + label.height + card.stripGap
            Repeater {
                model: card.strip
                Rectangle {
                    required property string modelData
                    required property int index
                    readonly property real end: card.stripHeight / 2
                    width: (face.width - 2 * card.padX) / card.strip.length
                    height: card.stripHeight
                    topLeftRadius: index === 0 ? end : 0
                    bottomLeftRadius: index === 0 ? end : 0
                    topRightRadius: index === card.strip.length - 1 ? end : 0
                    bottomRightRadius: index === card.strip.length - 1 ? end : 0
                    color: card.role(modelData)
                }
            }
        }
    }
    Rectangle {
        visible: card.chosen
        x: -Tokens.chosenRingGap
        y: -Tokens.chosenRingGap
    HoverHandler { cursorShape: Qt.PointingHandCursor }
        width: card.width + 2 * Tokens.chosenRingGap
        height: card.height + 2 * Tokens.chosenRingGap
        radius: face.radius + Tokens.chosenRingGap
        color: "transparent"
        border.width: Tokens.chosenRingGap
        border.color: Theme.alpha(Theme.accent, card.haloAlpha)
    }
    FocusRing {
        visible: card.activeFocus && !card.chosen
        around: face
        cornerRadius: face.radius
    }

    Pending { id: waiting; active: card.busy }
    TapHandler { id: tap; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: card.picked() }
}
