pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: face

    required property var call
    property string line
    property bool small: false

    spacing: Tokens.callNameGap

    Avatar {
        anchors.horizontalCenter: parent.horizontalCenter
        size: face.small ? Tokens.roundControl : Tokens.callAvatar
        ink: "white"
        name: face.call.name ?? ""
        picture: face.call.picture ?? ""
    }
    Gap { height: Tokens.controlGap; visible: !face.small }
    StageLabel {
        width: face.width
        visible: !face.small
        horizontalAlignment: Text.AlignHCenter
        role: "title"
        wrapMode: Text.Wrap
        maximumLineCount: 2
        text: face.call.name ?? ""
    }
    StageLabel {
        width: face.width
        visible: !face.small
        horizontalAlignment: Text.AlignHCenter
        role: "sub"
        quiet: true
        num: true
        text: face.line
    }
    Gap { height: Tokens.controlGap; visible: crowd.visible }
    CallCrowd {
        id: crowd
        anchors.horizontalCenter: parent.horizontalCenter
        visible: !face.small && !!face.call.group && people.length > 0
        call: face.call
    }
}
