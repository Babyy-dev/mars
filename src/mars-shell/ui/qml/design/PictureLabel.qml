pragma ComponentBehavior: Bound
import QtQuick

Rectangle {
    id: label

    property string text
    readonly property real padY: 3

    visible: text !== ""
    implicitWidth: words.implicitWidth + 2 * Tokens.pad
    implicitHeight: words.implicitHeight + 2 * padY
    radius: height / 2
    color: Qt.rgba(0, 0, 0, Tokens.pictureLabelAlpha)

    StageLabel {
        id: words
        anchors.centerIn: parent
        font.pixelSize: Tokens.caption
        font.weight: Font.DemiBold
        text: label.text
    }
}
