pragma ComponentBehavior: Bound
import QtQuick

Column {
    id: transcript

    required property var message
    required property ChatView chatView
    readonly property string words: message.transcript ?? ""
    readonly property bool shown: chatView.mailFolds.partShown("transcript", message.id ?? "")

    visible: !!message.clip && words !== ""
    topPadding: Tokens.chatMarkGap

    PillButton {
        objectName: "chat.transcript"
        glyph: Tokens.glyphTranscript
        text: transcript.shown ? "Hide transcript" : "Transcript"
        onClicked: transcript.chatView.mailFolds.showPart("transcript", transcript.message.id ?? "", !transcript.shown)
    }
    Grow {
        width: transcript.width
        open: transcript.shown
        ReadText {
            width: parent.width
            topPadding: Tokens.chatMarkGap
            shown: transcript.words
            color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
        }
    }
}
