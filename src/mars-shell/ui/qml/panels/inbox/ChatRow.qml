pragma ComponentBehavior: Bound
import QtQuick

ListRow {
    id: chatRow
    required property var chat
    property bool chosen: false
    property string draft: ""
    readonly property bool unread: (chat.unread ?? 0) > 0 || !!chat.dot
    readonly property bool hasDraft: draft.trim() !== ""
    signal picked()
    signal menuAsked(real x, real y)

    component RowMark: Glyph {
        anchors.verticalCenter: parent.verticalCenter
        font.pixelSize: Tokens.secondary
        color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
    }

    padX: Tokens.chatRowPad
    selected: chosen
    onClicked: picked()

    TapHandler {
        gesturePolicy: TapHandler.ReleaseWithinBounds
        acceptedButtons: Qt.RightButton
        onPressedChanged: if (pressed) chatRow.menuAsked(point.position.x, point.position.y)
    }

    Item {
        id: face
        width: Tokens.chatAvatar
        height: Tokens.chatAvatar
        Avatar {
            size: Tokens.chatAvatar
            name: chatRow.chat.name ?? ""
            picture: chatRow.chat.picture ?? ""
            mark: chatRow.chat.mark ?? ""
            markAtTop: badge.visible
        }
        AppMark {
            id: badge
            visible: (chatRow.chat.badge ?? "") !== ""
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            glyph: chatRow.chat.badge ?? ""
            tint: chatRow.chat.badge_tint ?? ""
            picture: chatRow.chat.badge_picture ?? ""
        }
    }

    Column {
        anchors.verticalCenter: face.verticalCenter
        x: face.width + Tokens.chatAvatarGap
        width: tail.x - x - Tokens.chatTailGap
        NameLine {
            width: parent.width
            words.role: chatRow.unread ? "nameUnread" : "name"
            text: chatRow.chat.name ?? ""
            emoji: chatRow.chat.status_emoji ?? ""
            picture: chatRow.chat.status_emoji_file ?? ""
            tip: chatRow.chat.status_text ?? ""
        }
        Row {
            width: parent.width
            spacing: Tokens.chatMarkGap
            Txt {
                id: draftMark
                visible: chatRow.hasDraft
                role: "accent"
                text: "Draft:"
            }
            Txt {
                width: parent.width - (draftMark.visible ? draftMark.width + parent.spacing : 0)
                elide: Text.ElideRight
                role: "sub"
                color: chatRow.unread ? Theme.alpha(Theme.fg, Tokens.chatUnreadLineAlpha) : Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
                text: chatRow.hasDraft ? chatRow.draft.trim().split(/\s+/).join(" ") : (chatRow.chat.line ?? "")
            }
        }
    }

    Column {
        id: tail
        anchors.verticalCenter: face.verticalCenter
        anchors.right: parent.right
        spacing: Tokens.markGap / 2
        Txt {
            anchors.right: parent.right
            role: "caption"
            num: true
            text: chatRow.chat.when ?? ""
        }
        Row {
            anchors.right: parent.right
            height: Tokens.countHeight
            spacing: Tokens.chatMarkGap
            RowMark {
                visible: !!chatRow.chat.attached
                text: Tokens.glyphAttach
            }
            RowMark {
                visible: !!chatRow.chat.pinned
                text: Tokens.glyphPin
            }
            RowMark {
                visible: !!chatRow.chat.muted
                text: Tokens.glyphMuted
            }
            Count {
                visible: !!chatRow.chat.mentioned
                anchors.verticalCenter: parent.verticalCenter
                mark: "@"
                accent: true
                quiet: !!chatRow.chat.muted
            }
            Count {
                id: marks
                visible: !!chatRow.chat.count_shown || !!chatRow.chat.dot
                opacity: visible ? 1 : 0
                anchors.verticalCenter: parent.verticalCenter
                value: Number(chatRow.chat.count ?? 0)
                dot: !!chatRow.chat.dot
                accent: true
                quiet: !!chatRow.chat.muted
            }
        }
    }
}
