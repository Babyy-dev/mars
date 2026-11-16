pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: tag
    property string glyph
    property string tint: ""
    property string name
    readonly property int tagHeight: 20
    readonly property int padX: 8
    readonly property int glyphGap: 5
    readonly property real groundAlpha: 0.07
    readonly property real nameAlpha: 0.75
    implicitWidth: words.implicitWidth + 2 * padX
    implicitHeight: tagHeight
    radius: height / 2
    color: Theme.alpha(Theme.fg, groundAlpha)
    Row {
        id: words
        anchors.centerIn: parent
        spacing: tag.glyphGap
        Glyph {
            anchors.verticalCenter: parent.verticalCenter
            text: tag.glyph
            font.pixelSize: Tokens.caption
            color: tag.tint !== "" ? Theme.role(tag.tint) : Theme.fg
        }
        Txt {
            anchors.verticalCenter: parent.verticalCenter
            text: tag.name
            font.pixelSize: Tokens.caption
            font.weight: Font.DemiBold
            color: Theme.alpha(Theme.fg, tag.nameAlpha)
        }
    }
}
