pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: label

    property string glyph
    property string text
    property string sub
    property bool strong: false
    default property alias trailing: end.data

    width: parent ? parent.width : implicitWidth
    implicitWidth: words.x + Math.max(name.implicitWidth, subText.visible ? subText.implicitWidth : 0) + (end.width > 0 ? Tokens.iconGap + end.width : 0)
    implicitHeight: Math.max(mark.implicitHeight, words.implicitHeight, end.height)

    Glyph {
        id: mark
        anchors.verticalCenter: parent.verticalCenter
        width: Tokens.leadIcon
        text: label.glyph
    }
    Column {
        id: words
        anchors.verticalCenter: parent.verticalCenter
        x: Tokens.leadIcon + Tokens.iconGap
        width: label.width - x - (end.width > 0 ? Tokens.iconGap + end.width : 0)
        Txt {
            id: name
            width: Math.min(implicitWidth, words.width)
            horizontalAlignment: Text.AlignLeft
            elide: Text.ElideRight
            role: label.strong ? "strong" : ""
            text: label.text
        }
        Txt {
            id: subText
            visible: label.sub !== ""
            width: Math.min(implicitWidth, words.width)
            horizontalAlignment: Text.AlignLeft
            elide: Text.ElideRight
            role: "meta"
            text: label.sub
        }
    }
    Row {
        id: end
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.iconGap
    }
}
