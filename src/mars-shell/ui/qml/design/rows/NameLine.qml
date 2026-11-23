pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: line

    property string text
    property string emoji
    property string picture
    property string tip
    property string org
    property int emojiSize: Tokens.statusEmoji
    property real room: width
    readonly property alias words: nameText
    readonly property real naturalWidth: nameText.implicitWidth + (mark.visible ? mark.implicitWidth + spacing : 0)
                                         + (orgText.visible ? orgText.implicitWidth + spacing : 0)
    readonly property real orgRoom: orgText.visible ? orgText.width + spacing : 0

    spacing: Tokens.chatMarkGap

    Txt {
        id: nameText
        width: Math.max(0, Math.min(implicitWidth, line.room - (mark.visible ? mark.width + line.spacing : 0) - line.orgRoom))
        elide: Text.ElideRight
        maximumLineCount: 1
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
    Txt {
        id: orgText
        visible: line.org !== ""
        anchors.verticalCenter: nameText.verticalCenter
        width: Math.min(implicitWidth, line.room / 2)
        elide: Text.ElideRight
        size: nameText.size
        color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
        text: line.org
    }
}
