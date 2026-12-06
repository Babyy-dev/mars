pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: words

    required property var message
    required property ChatView chatView
    property bool captionOnly: false
    property bool voice: false
    property bool kindGlyph: false
    property string pollTotal

    readonly property string kind: message.kind ?? "text"
    readonly property bool hasRich: message.rich !== undefined
    readonly property string said: voice ? chatView.voiceLength(message)
                                  : hasRich ? message.rich
                                  : kind === "text" ? message.text ?? "" : ""
    readonly property real stampRoom: stamp.text !== "" ? stamp.leading + stamp.implicitWidth : 0
    readonly property bool playing: chatView.playingId === (message.id ?? "")

    implicitWidth: lead.implicitWidth + (captionOnly ? 0 : wordsText.implicitWidth) + total.implicitWidth + stampRoom
    implicitHeight: Math.max(lead.height, wordsText.visible ? wordsText.implicitHeight : 0, stamp.implicitHeight, total.implicitHeight)

    function linkUnder(from: Item, x: real, y: real): string { return wordsText.linkUnder(from, x, y) }

    Row {
        id: lead
        Glyph {
            visible: words.kindGlyph
            rightPadding: Tokens.controlGap
            text: words.chatView.kindGlyph(words.kind)
            font.pixelSize: Tokens.title
            color: Theme.alpha(Theme.fg, Tokens.glyphAlpha)
            HoverHandler { enabled: words.chatView.fetchable(words.kind); cursorShape: Qt.PointingHandCursor }
            TapHandler {
                gesturePolicy: TapHandler.ReleaseWithinBounds
                enabled: words.chatView.fetchable(words.kind)
                onTapped: words.chatView.fetch(words.message)
            }
        }
        VoiceNote {
            visible: words.voice
            playing: words.playing && words.chatView.playerPlaying
            played: words.playing ? words.chatView.playedShare : 0
            onToggled: words.chatView.play(words.message)
        }
    }
    ReadText {
        id: wordsText
        visible: words.said !== ""
        x: lead.width
        width: words.width - lead.width - total.width - words.stampRoom
        shown: words.said
        rich: words.hasRich && !words.voice
        color: words.message.kind === "deleted" ? Theme.alpha(Theme.fg, Tokens.secondaryAlpha) : Theme.fg
        font.italic: words.message.kind === "deleted"
        font.family: words.message.big ? Tokens.fontEmoji : Tokens.fontText
        size: words.message.big ? Math.round(Tokens.messageBigEmoji * Tokens.emojiScale) : Tokens.body
        onLinkActivated: link => words.chatView.openLink(words.message, link)
    }
    Txt {
        id: total
        visible: words.pollTotal !== ""
        x: wordsText.visible ? wordsText.x + wordsText.width : lead.width
        anchors.bottom: parent.bottom
        role: "caption"
        text: words.pollTotal
    }
    MessageStamp {
        id: stamp
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        at: words.chatView.stampOf(words.message)
        ticks: words.message.ticks ?? ""
    }
}
