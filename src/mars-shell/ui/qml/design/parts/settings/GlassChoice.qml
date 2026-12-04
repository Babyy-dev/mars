pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: choice

    required property var wallpaper
    property var look: null
    property bool custom: false
    property string name
    property bool chosen: false
    property bool busy: false
    signal picked()

    readonly property int nameAbove: 5

    Nudge {
        id: tile
        width: sample.implicitWidth
        height: sample.implicitHeight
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

        GlassSample {
            id: sample
            width: tile.width
            height: tile.height
            wallpaper: choice.wallpaper
            look: choice.look
            custom: choice.custom
            Spinner {
                anchors.centerIn: parent
                visible: waiting.shown
                spinning: waiting.shown
            }
        }
        ChosenRing {
            corner: sample.corner
            chosen: choice.chosen
            hovered: hover.hovered
        }
        FocusRing {
            visible: tile.activeFocus && !choice.chosen
            around: sample
            cornerRadius: sample.corner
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
