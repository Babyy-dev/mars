pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: head
    required property var chatState
    required property var account
    required property string about
    readonly property var chat: chatState.chat ?? ({})
    property string failure: ""
    signal findAsked()
    signal detailsAsked()
    signal callAsked(bool video)

    function callFailed(why: string): void {
        failure = `Couldn't call: ${why}`
        failureTimer.restart()
    }

    implicitHeight: Math.max(face.height, words.implicitHeight) + Tokens.threadHeadBelow + 1

    Timer { id: failureTimer; interval: Tokens.callFailureMs; onTriggered: head.failure = "" }

    Avatar {
        id: face
        size: Tokens.threadHeadAvatar
        name: head.chat.name ?? ""
        picture: head.chat.picture ?? ""
        HoverHandler { cursorShape: Qt.PointingHandCursor }
        TapHandler { gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: head.detailsAsked() }
    }

    Column {
        id: words
        x: face.width + Tokens.threadHeadGap
        width: actions.x - x - Tokens.chatTailGap
        anchors.verticalCenter: face.verticalCenter
        Row {
            width: parent.width
            spacing: Tokens.chatTailGap
            Txt {
                id: nameText
                width: Math.min(implicitWidth, parent.width - tag.width - parent.spacing)
                elide: Text.ElideRight
                role: "title"
                text: head.chat.name ?? ""
            }
            AppTag {
                id: tag
                visible: (head.account.name ?? "") !== ""
                anchors.verticalCenter: nameText.verticalCenter
                glyph: head.account.glyph ?? ""
                tint: head.account.tint ?? ""
                name: head.account.name ?? ""
            }
        }
        Txt {
            width: parent.width
            elide: Text.ElideRight
            role: "sub"
            visible: text !== ""
            text: head.failure !== "" ? head.failure : (head.about || (head.chatState.subtitle ?? ""))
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
