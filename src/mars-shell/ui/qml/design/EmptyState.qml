pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: empty
    property string glyph
    property string text
    width: parent ? parent.width : implicitWidth
    Glyph {
        anchors.horizontalCenter: parent.horizontalCenter
        topPadding: Tokens.emptyAbove
        bottomPadding: Tokens.controlGap
        text: empty.glyph
        font.pixelSize: Tokens.glyphVacant
        color: Theme.alpha(Theme.fg, Tokens.quietAlpha)
    }
    Txt { anchors.horizontalCenter: parent.horizontalCenter; horizontalAlignment: Text.AlignHCenter; role: "meta"; text: empty.text }
}
