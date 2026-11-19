pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: head
    required property var chatState
    required property var account
    required property string about
    readonly property var chat: chatState.chat ?? ({})
    readonly property var labels: chatState.labels ?? []
    property string failure: ""
    signal findAsked()
    signal detailsAsked()
    signal callAsked(bool video)
    signal huddleAsked()

    function callFailed(why: string): void { fail(`Couldn't call: ${why}`) }
    function fail(words: string): void {
        failure = words
        failureTimer.restart()
    }

    readonly property real rowHeight: Math.max(face.height, words.implicitHeight)
    implicitHeight: rowHeight + Tokens.threadHeadBelow + 1

    Timer { id: failureTimer; interval: Tokens.callFailureMs; onTriggered: head.failure = "" }

    Avatar {
        id: face
        y: (head.rowHeight - height) / 2
        size: Tokens.threadHeadAvatar
        name: head.chat.name ?? ""
        picture: head.chat.picture ?? ""
        mark: head.chatState.mark ?? ""
        HoverHandler { cursorShape: Qt.PointingHandCursor }
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: head.detailsAsked() }
    }

    Column {
        id: words
        x: face.width + Tokens.threadHeadGap
        y: (head.rowHeight - implicitHeight) / 2
        width: actions.x - x - Tokens.chatTailGap
        Row {
            width: parent.width
            spacing: Tokens.chatTailGap
            NameLine {
                id: nameText
                room: parent.width - tag.width - parent.spacing
                words.role: "title"
                text: head.chat.name ?? ""
                emoji: head.chatState.status_emoji ?? ""
                picture: head.chatState.status_emoji_file ?? ""
                org: head.chat.org ?? ""
            }
            Chip {
                id: tag
                visible: (head.account.name ?? "") !== ""
                anchors.verticalCenter: nameText.verticalCenter
                glyph: head.account.glyph ?? ""
                picture: head.account.picture ?? ""
                tint: head.account.tint ?? ""
                text: head.account.name ?? ""
            }
        }
        Flow {
            width: parent.width
            visible: head.labels.length > 0
            topPadding: Tokens.chatMarkGap
            bottomPadding: Tokens.chatMarkGap
            spacing: Tokens.chatMarkGap
            Repeater {
                model: head.labels
                Chip {
                    required property string modelData
                    width: Math.min(implicitWidth, parent.width)
                    glyph: Tokens.glyphLabel
                    text: modelData
                }
            }
        }
        Row {
            visible: !!head.chatState.huddle
            spacing: Tokens.chatMarkGap
            topPadding: Tokens.chatMarkGap
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                text: Tokens.glyphHuddle
                font.pixelSize: Tokens.secondary
                color: Theme.green
            }
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                role: "sub"
                text: "Huddle on"
            }
            PillButton {
                objectName: "inbox.huddle.join"
                anchors.verticalCenter: parent.verticalCenter
                text: "Join"
                tip: "Join the huddle in the browser"
                onClicked: head.huddleAsked()
            }
        }
        Txt {
            width: parent.width
            elide: Text.ElideRight
            role: "sub"
            visible: text !== ""
            text: head.failure !== "" ? head.failure : head.chatState.typing ? head.about : (head.chatState.status_line || head.about || (head.chatState.subtitle ?? ""))
        }
        HoverHandler {
            cursorShape: Qt.PointingHandCursor
            onHoveredChanged: hovered ? Tip.hover(words, "Details") : Tip.leave(words)
        }
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: head.detailsAsked() }
    }

    Row {
        id: actions
        anchors.right: parent.right
        anchors.verticalCenter: face.verticalCenter
        spacing: Tokens.controlGap
        component HeadButton: Button {
            id: headButton
            property string tip
            kind: "icon"
            width: Tokens.threadHeadButton
            height: Tokens.threadHeadButton
            glyphSize: Tokens.glyph
            HoverHandler { onHoveredChanged: hovered ? Tip.hover(headButton, headButton.tip) : Tip.leave(headButton) }
        }
        HeadButton {
            objectName: "inbox.find"
            glyph: Tokens.glyphSearch
            tip: "Search this chat (Ctrl+F)"
            onClicked: head.findAsked()
        }
        HeadButton {
            objectName: "inbox.video"
            visible: !!head.chatState.calls
            glyph: Tokens.glyphVideoCall
            tip: "Video call"
            onClicked: head.callAsked(true)
        }
        HeadButton {
            objectName: "inbox.call"
            visible: !!head.chatState.calls
            glyph: Tokens.glyphVoiceCall
            tip: "Voice call"
            onClicked: head.callAsked(false)
        }
    }

    Hairline {
        anchors.bottom: parent.bottom
        width: parent.width
    }
}
