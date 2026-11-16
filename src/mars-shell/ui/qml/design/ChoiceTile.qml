pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: choice

    property string glyph
    property string name
    property bool chosen: false
    signal picked()
    signal pointed()

    readonly property int side: 64
    readonly property int nameAbove: 8
    readonly property int nameBelow: 2

    Tile {
        width: choice.side
        height: choice.side
        padTop: 0
        padBottom: 0
        activeFocusOnTab: false
        glyph: choice.glyph
        glyphSize: Tokens.display
        chosen: choice.chosen
        onClicked: choice.picked()
    }
    Txt {
        anchors.horizontalCenter: parent.horizontalCenter
        topPadding: choice.nameAbove
        bottomPadding: choice.nameBelow
        text: choice.name
        font.pixelSize: Tokens.caption
        color: choice.chosen ? Theme.fg : Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
    }

    HoverHandler {
        onHoveredChanged: if (hovered) choice.pointed()
    }
}
