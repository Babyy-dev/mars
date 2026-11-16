pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: stage
    required property var post
    required property color subInk
    readonly property string kind: post.kind ?? "text"
    readonly property string text: post.text ?? ""

    TextCard {
        visible: stage.kind === "text"
        anchors.centerIn: parent
        height: parent.height
        width: Math.min(parent.width, height * upright)
        text: stage.text
        ground: (stage.post.background ?? "") !== "" ? stage.post.background : defaultGround
    }
    RoundImage {
        visible: stage.kind === "image" || stage.kind === "video"
        anchors.fill: parent
        radius: Tokens.card
        fillMode: Image.PreserveAspectFit
        source: (stage.post.media ?? stage.post.thumb ?? "") !== "" ? "file://" + (stage.post.media ?? stage.post.thumb) : ""
    }
    Column {
        visible: stage.kind === "voice" || stage.kind === "audio"
        anchors.centerIn: parent
        spacing: Tokens.pad
        Glyph { anchors.horizontalCenter: parent.horizontalCenter; text: Tokens.glyphMic; font.pixelSize: Tokens.statusVoiceGlyph; color: stage.subInk }
        Txt { anchors.horizontalCenter: parent.horizontalCenter; role: "sub"; color: stage.subInk; text: "Voice note" }
    }
    Txt {
        visible: ["text", "image", "video", "voice", "audio"].indexOf(stage.kind) < 0
        anchors.centerIn: parent
        role: "sub"
        color: stage.subInk
        text: "Open it on your phone"
    }
}
