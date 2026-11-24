pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: label

    property string glyph
    property string text
    property bool strong: false
    default property alias trailing: end.data

    width: parent ? parent.width : implicitWidth
    implicitWidth: name.x + name.implicitWidth + (end.width > 0 ? Tokens.iconGap + end.width : 0)
    implicitHeight: Math.max(mark.implicitHeight, name.implicitHeight, end.height)

    Glyph {
        id: mark
        anchors.verticalCenter: parent.verticalCenter
        width: Tokens.leadIcon
        text: label.glyph
    }
    Txt {
        id: name
        anchors.verticalCenter: parent.verticalCenter
        x: Tokens.leadIcon + Tokens.iconGap
        width: Math.min(implicitWidth, label.width - x - (end.width > 0 ? Tokens.iconGap + end.width : 0))
        horizontalAlignment: Text.AlignLeft
        elide: Text.ElideRight
        role: label.strong ? "strong" : ""
        text: label.text
    }
    Row {
        id: end
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.iconGap
    }
}
