pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: line

    property string text
    property string emoji
    property string picture
    property string tip
    property int emojiSize: Tokens.statusEmoji
    property real room: width
    readonly property alias words: nameText
    readonly property real naturalWidth: nameText.implicitWidth + (mark.visible ? mark.implicitWidth + spacing : 0)

    spacing: Tokens.chatMarkGap

    Txt {
        id: nameText
        width: Math.max(0, Math.min(implicitWidth, line.room - (mark.visible ? mark.width + line.spacing : 0)))
        elide: Text.ElideRight
        text: line.text
    }
    StatusEmoji {
        id: mark
        anchors.verticalCenter: nameText.verticalCenter
        size: line.emojiSize
        emoji: line.emoji
        picture: line.picture
        tip: line.tip
    }
}
