pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: mark
    property string glyph
    property string tint: ""
    readonly property int markSize: 18
    readonly property int glyphSize: 11
    width: markSize
    height: markSize
    radius: markSize / 2
    color: Theme.bg
    Glyph {
        anchors.centerIn: parent
        text: mark.glyph
        font.pixelSize: mark.glyphSize
        color: mark.tint !== "" ? Theme.role(mark.tint) : Theme.fg
    }
}
