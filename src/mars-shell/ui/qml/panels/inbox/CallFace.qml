pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: face

    required property var call
    property string line
    property bool small: false
    readonly property bool crowded: !small && !!call.group && (call.people ?? []).length > 0
    readonly property real wordsWidth: Math.min(width, Math.max(title.implicitWidth, words.implicitWidth))

    spacing: Tokens.callNameGap

    Avatar {
        anchors.horizontalCenter: parent.horizontalCenter
        visible: !face.crowded
        size: face.small ? Tokens.roundControl : Tokens.callAvatar
        ink: "white"
        name: face.call.name ?? ""
        picture: face.call.picture ?? ""
    }
    CallCrowd {
        anchors.horizontalCenter: parent.horizontalCenter
        visible: face.crowded
        call: face.call
        room: face.width - 2 * Tokens.roundControlCompact
    }
    Gap { height: Tokens.controlGap; visible: !face.small }
    StageLabel {
        id: title
        width: face.width
        visible: !face.small
        horizontalAlignment: Text.AlignHCenter
        role: "title"
        wrapMode: Text.Wrap
        maximumLineCount: 2
        text: face.call.name ?? ""
    }
    StageLabel {
        id: words
        width: face.width
        visible: !face.small
        horizontalAlignment: Text.AlignHCenter
        role: "sub"
        quiet: true
        num: true
        text: face.line
    }
}
