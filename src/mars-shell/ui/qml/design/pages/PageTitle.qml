pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: title

    property string glyph
    property string text

    spacing: Tokens.iconGap

    Glyph {
        anchors.verticalCenter: parent.verticalCenter
        width: Tokens.leadIcon
        color: Theme.accent
        text: title.glyph
    }
    Txt {
        anchors.verticalCenter: parent.verticalCenter
        role: "headline"
        text: title.text
    }
}
