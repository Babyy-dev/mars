pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: card

    required property string name
    property bool chosen: false
    property bool busy: false
    property bool playable: true
    property bool previewing: false
    signal picked()
    signal played()

    readonly property real padX: 10
    readonly property real padY: 9

    pressed: tap.pressed
    activeFocusOnTab: true
    Keys.onPressed: event => {
        if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
            event.accepted = true
            card.picked()
        }
    }
    implicitWidth: Tokens.schemeCardWidth
    implicitHeight: Tokens.iconButton + 2 * padY

    CardFace {
        id: face
        width: card.width
        height: card.height
        color: Theme.alpha(Theme.fg, Tokens.fill)
        chosen: card.chosen

        PlayButton {
            id: play
            x: (parent.height - height) / 2
            anchors.verticalCenter: parent.verticalCenter
            shown: card.playable
            busy: card.previewing
            onClicked: card.played()
        }
        Txt {
            x: play.x + play.width + Tokens.markGap
            width: (waiting.shown ? spinner.x - Tokens.controlGap : parent.width - card.padX) - x
            height: parent.height
            role: "strong"
            elide: Text.ElideRight
            text: card.name
        }
        Spinner {
            id: spinner
            x: parent.width - width - card.padX
            anchors.verticalCenter: parent.verticalCenter
            visible: waiting.shown
            spinning: waiting.shown
        }
    }
    FocusRing {
        visible: card.activeFocus && !card.chosen
        around: face
        cornerRadius: face.radius
    }

    Pending { id: waiting; active: card.busy }
    HoverHandler { parent: card.hits; cursorShape: Qt.PointingHandCursor }
    TapHandler { id: tap; parent: card.hits; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: card.picked() }
}
