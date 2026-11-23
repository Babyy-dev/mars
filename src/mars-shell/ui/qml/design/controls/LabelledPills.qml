pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: line

    property string label
    property var choices: []
    property var chosen: null
    property real inset: 0
    signal picked(var key)

    implicitWidth: words.implicitWidth + Tokens.gap + pills.implicitWidth + 2 * inset
    implicitHeight: Math.max(words.implicitHeight, pills.implicitHeight)

    Txt {
        id: words
        x: line.inset
        height: parent.height
        role: "header"
        text: line.label
    }
    PillRow {
        id: pills
        anchors.right: parent.right
        anchors.rightMargin: line.inset
        anchors.verticalCenter: parent.verticalCenter
        choices: line.choices
        chosen: line.chosen
        onPicked: key => line.picked(key)
    }
}
