pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: usage

    property string code
    property string description
    signal copy()

    implicitHeight: Math.max(words.implicitHeight, button.implicitHeight)

    Column {
        id: words
        width: usage.width - button.width - Tokens.controlGap
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.usageLineGap
        Txt {
            width: parent.width
            mono: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: usage.code
        }
        Txt {
            width: parent.width
            visible: text !== ""
            role: "sub"
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: usage.description
        }
    }
    CopyButton {
        id: button
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        onCopy: usage.copy()
    }
}
