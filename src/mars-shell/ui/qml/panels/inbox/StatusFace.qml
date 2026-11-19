pragma ComponentBehavior: Bound
import QtQuick

Nudge {
    id: face
    required property var person
    property bool adding: false
    property var app: ({})
    signal clicked()

    pressed: tap.pressed
    opacity: person.muted ? Tokens.statusMutedAlpha : 1
    implicitWidth: column.implicitWidth + 2 * Tokens.statusFacePadX
    implicitHeight: column.implicitHeight + 2 * Tokens.statusFacePadY

    Tint {
        anchors.fill: parent
        radius: Tokens.control
        level: hover.hovered ? Tokens.hoverBare : 0
    }
    Column {
        id: column
        x: Tokens.statusFacePadX
        y: Tokens.statusFacePadY
        spacing: Tokens.chatMarkGap
        RingedAvatar {
            anchors.horizontalCenter: parent.horizontalCenter
            size: Tokens.statusFace
            name: face.person.me ? "You" : (face.person.name ?? "")
            picture: face.person.me ? "" : (face.person.picture ?? "")
            ring: face.adding ? "" : face.person.unseen ? "unseen" : "seen"
            adding: face.adding
            AppMark {
                visible: (face.app.glyph ?? "") !== ""
                anchors.right: parent.right
                anchors.top: parent.top
                glyph: face.app.glyph ?? ""
                tint: face.app.tint ?? ""
                picture: face.app.picture ?? ""
            }
        }
        Txt {
            width: Tokens.statusNameWidth
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
            role: "caption"
            color: Theme.alpha(Theme.fg, Tokens.statusNameAlpha)
            text: face.person.me ? "You" : (face.person.short ?? face.person.name ?? "")
        }
    }
    HoverHandler {
        id: hover
        cursorShape: Qt.PointingHandCursor
        onHoveredChanged: hovered ? Tip.hover(face, face.person.tooltip ?? "") : Tip.leave(face)
    }
    TapHandler { id: tap; gesturePolicy: TapHandler.ReleaseWithinBounds; onTapped: face.clicked() }
}
