pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: row

    required property Composer composer
    required property MentionList mentions
    readonly property alias field: field
    signal pollAsked()
    signal placeAsked()

    topPadding: Tokens.messageGap
    spacing: Tokens.controlGap

    function chooseFile(): void {
        composer.chatView.act("choose_file", {}, answer => {
            if (answer.path)
                row.composer.attach(answer.path)
        })
    }

    Menu { id: attachMenu }

    Button {
        id: attach
        visible: row.composer.attachable
        anchors.bottom: parent.bottom
        width: Tokens.composeButton
        height: Tokens.composeButton
        kind: "icon"
        glyph: Tokens.glyphAttach
        glyphSize: Tokens.composeGlyph
        activeFocusOnTab: false
        onClicked: row.composer.mail || row.composer.chatView.inReplies ? row.chooseFile()
                                     : attachMenu.under(attach, [["Photo or file…", () => row.chooseFile()],
                                                                 ["Camera…", () => row.composer.chatView.openCamera()], ["Poll…", () => row.pollAsked()],
                                                                 ["Contact…", () => row.composer.chatView.shareContact()],
                                                                 ["Place…", () => row.placeAsked()]], "")
        HoverHandler {
            onHoveredChanged: hovered ? Tip.hover(attach, row.composer.mail || row.composer.chatView.inReplies ? "Attach a file (or drop it here)"
                                                                            : "Send a photo or a file (or drop it here), one from the camera, a poll, a contact or a place")
                                      : Tip.leave(attach)
        }
    }
    MultilineField {
        id: field
        objectName: "inbox.thread.field"
        width: row.width - x - Tokens.composeButton - row.spacing
        lines: row.composer.mail && !row.composer.chatView.narrow ? Tokens.mailReplyLines : Tokens.composeLines
        focus: true
        placeholder: row.composer.said !== "" ? row.composer.said
                   : row.composer.mail ? (row.composer.everyone ? "Reply to everyone" : "Reply")
                   : row.composer.attachment !== "" ? "Add a caption" : "Message"
        onKeyPressed: event => {
            if (!row.composer.mail && row.mentions.key(event))
                return
            const enter = event.key === Qt.Key_Return || event.key === Qt.Key_Enter
            if (event.key === Qt.Key_F && (event.modifiers & Qt.ControlModifier)) {
                row.composer.chatView.openFind()
                event.accepted = true
            } else if (row.composer.mail) {
                if (enter && (event.modifiers & Qt.ControlModifier)) {
                    row.composer.send()
                    event.accepted = true
                }
            } else if ((event.key === Qt.Key_Up || event.key === Qt.Key_Down) && event.modifiers === Qt.NoModifier) {
                event.accepted = row.composer.recall(event.key === Qt.Key_Up)
            } else if (enter && !(event.modifiers & Qt.ShiftModifier)) {
                row.composer.send()
                event.accepted = true
            }
        }
    }
    Button {
        id: mic
        visible: row.composer.micShown
        anchors.bottom: parent.bottom
        width: Tokens.composeButton
        height: Tokens.composeButton
        kind: "icon"
        glyph: Tokens.glyphMic
        glyphSize: Tokens.composeGlyph
        activeFocusOnTab: false
        onClicked: row.composer.startRecording()
        HoverHandler { onHoveredChanged: hovered ? Tip.hover(mic, "Record a voice message") : Tip.leave(mic) }
    }
    Button {
        id: send
        visible: !row.composer.micShown
        enabled: row.composer.ready
        anchors.bottom: parent.bottom
        width: Tokens.composeButton
        height: Tokens.composeButton
        kind: "icon"
        glyph: Tokens.glyphSend
        glyphSize: Tokens.composeGlyph
        activeFocusOnTab: false
        onClicked: row.composer.send()
        HoverHandler {
            onHoveredChanged: hovered ? Tip.hover(send, row.composer.mail ? "Send (Ctrl+Enter)"
                                                       : row.composer.schedulable ? "Send (Enter). Right-click or hold to send later"
                                                       : "Send (Enter)")
                                      : Tip.leave(send)
        }
        TapHandler {
            enabled: row.composer.schedulable
            gesturePolicy: TapHandler.ReleaseWithinBounds
            acceptedButtons: Qt.RightButton
            onTapped: row.composer.offerLater(send)
        }
        TapHandler {
            enabled: row.composer.schedulable
            onLongPressed: row.composer.offerLater(send)
        }
    }
}
