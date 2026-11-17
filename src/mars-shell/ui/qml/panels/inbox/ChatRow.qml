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
        }
        AppMark {
            visible: (chatRow.chat.badge ?? "") !== ""
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            glyph: chatRow.chat.badge ?? ""
            tint: chatRow.chat.badge_tint ?? ""
        }
    }

    Column {
        anchors.verticalCenter: face.verticalCenter
        x: face.width + Tokens.chatAvatarGap
        width: tail.x - x - Tokens.chatTailGap
        Txt {
            width: parent.width
            elide: Text.ElideRight
            role: chatRow.unread ? "nameUnread" : "name"
            text: chatRow.chat.name ?? ""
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
            Glyph {
                visible: !!chatRow.chat.pinned
                anchors.verticalCenter: parent.verticalCenter
                text: Tokens.glyphPin
                font.pixelSize: Tokens.secondary
                color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
            }
            Glyph {
                visible: !!chatRow.chat.muted
                anchors.verticalCenter: parent.verticalCenter
                text: Tokens.glyphMuted
                font.pixelSize: Tokens.secondary
                color: Theme.alpha(Theme.fg, Tokens.tertiaryAlpha)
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
