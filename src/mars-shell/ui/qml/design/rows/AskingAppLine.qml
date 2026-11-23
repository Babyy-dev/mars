pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: line

    property string name
    property string icon
    property string title

    visible: name !== ""
    spacing: Tokens.iconGap

    Icon {
        anchors.verticalCenter: parent.verticalCenter
        name: line.icon
        symbolic: false
        size: Tokens.leadIcon
    }
    Column {
        anchors.verticalCenter: parent.verticalCenter
        Txt { role: "strong"; text: line.name }
        Txt { role: "sub"; visible: text !== ""; text: line.title }
    }
}
