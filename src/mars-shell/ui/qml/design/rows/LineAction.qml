pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: line
    property string text
    property bool footer: false
    property string action
    readonly property Item control: button
    signal acted()
    width: parent ? parent.width : implicitWidth
    height: button.height + (footer ? Tokens.pad : Tokens.fieldGap + Tokens.subLeadGap)
    Txt {
        y: line.footer ? Tokens.pad : 0
        width: parent.width - button.width
        height: button.height
        role: "meta"
        wrapMode: Text.Wrap
        text: line.text
    }
    Button {
        id: button
        y: line.footer ? Tokens.pad : 0
        anchors.right: parent.right
        kind: "plain"
        filled: true
        text: line.action
        onClicked: line.acted()
    }
}
