pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: ask

    property string question
    property string keepText: "Cancel"
    property string actionText
    signal confirmed()
    signal kept()

    implicitHeight: answers.implicitHeight

    Txt {
        anchors.left: parent.left
        anchors.right: answers.left
        anchors.rightMargin: Tokens.controlGap
        anchors.verticalCenter: parent.verticalCenter
        role: "sub"
        elide: Text.ElideMiddle
        text: ask.question
    }
    Row {
        id: answers
        anchors.right: parent.right
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.controlGap
        Button {
            filled: true
            text: ask.keepText
            onClicked: ask.kept()
        }
        Button {
            kind: "primary"
            text: ask.actionText
            onClicked: ask.confirmed()
        }
    }
}
