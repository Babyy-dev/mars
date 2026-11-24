pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: choice

    required property Menu menu
    required property real room
    property string label
    property var options: []
    property string value
    signal picked(string value)

    readonly property bool isACheck: options.length === 0
    readonly property string valueLabel: options.find(option => option.id === value)?.label ?? ""

    function menuEntries(): list<var> {
        return options.map(option => [option.label, () => choice.picked(option.id)].concat(option.id === value ? ["current"] : []))
    }

    implicitWidth: isACheck ? check.implicitWidth : listed.implicitWidth
    implicitHeight: isACheck ? check.implicitHeight : listed.implicitHeight
    width: Math.min(implicitWidth, room)

    CheckLine {
        id: check
        visible: choice.isACheck
        anchors.verticalCenter: parent.verticalCenter
        width: choice.width
        text: choice.label
        chosen: choice.value === "true"
        onToggled: choice.picked(check.chosen ? "false" : "true")
    }
    Row {
        id: listed
        visible: !choice.isACheck
        anchors.verticalCenter: parent.verticalCenter
        spacing: Tokens.controlGap
        Txt {
            id: named
            visible: choice.label !== ""
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, choice.room / 2)
            role: "sub"
            elide: Text.ElideRight
            text: choice.label
        }
        Button {
            id: opener
            anchors.verticalCenter: parent.verticalCenter
            most: choice.room - (named.visible ? named.width + listed.spacing : 0)
            glyph: Tokens.glyphDown
            text: choice.valueLabel
            onClicked: choice.menu.over(opener, choice.menuEntries(), "")
        }
    }
}
