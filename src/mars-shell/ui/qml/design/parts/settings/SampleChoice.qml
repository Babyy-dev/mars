pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: choice

    property string name
    property bool chosen: false
    property bool busy: false
    default property alias drawing: face.data
    signal picked()

    readonly property real corner: Tokens.control
    readonly property int sampleWidth: 56
    readonly property int sampleHeight: 36
    readonly property int nameAbove: 5

    Nudge {
        id: tile
        width: choice.sampleWidth
        height: choice.sampleHeight
        pressed: tap.pressed
        activeFocusOnTab: true
        Accessible.role: Accessible.RadioButton
        Accessible.name: choice.name
        Accessible.checked: choice.chosen
        Keys.onPressed: event => {
            if (ListKeys.activates(event)) {
                event.accepted = true
                choice.picked()
            }
        }

        Item {
            id: face
            width: tile.width
            height: tile.height
        }
        Spinner {
            anchors.centerIn: parent
            visible: waiting.shown
            spinning: waiting.shown
        }
        ChosenRing {
            corner: choice.corner
            chosen: choice.chosen
            hovered: hover.hovered
        }
        FocusRing {
            visible: tile.activeFocus && !choice.chosen
            around: face
            cornerRadius: choice.corner
        }

        Pending { id: waiting; active: choice.busy }
        HoverHandler { id: hover; parent: tile.hits; cursorShape: Qt.PointingHandCursor }
        TapHandler { id: tap; parent: tile.hits; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: choice.picked() }
    }
    Txt {
        anchors.horizontalCenter: parent.horizontalCenter
        topPadding: choice.nameAbove
        text: choice.name
        size: Tokens.caption
        color: choice.chosen ? Theme.fg : Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
    }
}
