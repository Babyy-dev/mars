pragma ComponentBehavior: Bound
import QtQuick

RoundedBox {
    id: mark
    property string glyph
    property string tint: ""
    property string picture
    readonly property int markSize: 18
    readonly property int glyphSize: 11
    readonly property int ring: 1
    readonly property bool pictured: shown.status === Image.Ready
    width: markSize
    height: markSize
    radius: pictured ? shown.radius + ring : markSize / 2
    color: Theme.bg
    Glyph {
        anchors.centerIn: parent
        visible: !mark.pictured
        text: mark.glyph
        font.pixelSize: mark.glyphSize
        color: mark.tint !== "" ? Theme.role(mark.tint) : Theme.fg
    }
    AccountPicture {
        id: shown
        anchors.centerIn: parent
        size: mark.markSize - 2 * mark.ring
        picture: mark.picture
    }
}
