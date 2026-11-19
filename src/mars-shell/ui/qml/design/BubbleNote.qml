pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: note

    property string glyph
    property string heading
    property string words
    property string tip
    property real maxWidth: Infinity
    property bool tappable: true
    signal clicked()

    readonly property int padX: 4
    readonly property int padY: 1
    readonly property real wordsAlpha: hover.hovered ? Tokens.secondaryAlpha : Tokens.tertiaryAlpha

    implicitWidth: line.implicitWidth + 2 * padX
    implicitHeight: line.implicitHeight + 2 * padY
    width: Math.min(implicitWidth, maxWidth)

    Tint {
        anchors.fill: parent
        radius: Tokens.small
        level: tap.pressed ? Tokens.selected : 0
    }
    Row {
        id: line
        x: note.padX
        y: note.padY
        spacing: Tokens.chatMarkGap
        Glyph {
            visible: note.glyph !== ""
            anchors.verticalCenter: parent.verticalCenter
            text: note.glyph
            font.pixelSize: Tokens.caption
            color: Theme.alpha(Theme.fg, note.wordsAlpha)
        }
        Txt {
            visible: note.heading !== ""
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, note.maxWidth - 2 * note.padX - x)
            role: "strong"
            size: Tokens.caption
            elide: Text.ElideRight
            color: Theme.alpha(Theme.fg, Tokens.secondaryAlpha)
            text: note.heading
        }
        Txt {
            visible: note.words !== ""
            anchors.verticalCenter: parent.verticalCenter
            width: Math.max(0, Math.min(implicitWidth, note.maxWidth - 2 * note.padX - x))
            role: "caption"
            elide: Text.ElideRight
            color: Theme.alpha(Theme.fg, note.wordsAlpha)
            textFormat: Text.StyledText
            text: note.words
        }
    }
    HoverHandler {
        id: hover
        onHoveredChanged: hovered && note.tip !== "" ? Tip.hover(note, note.tip) : Tip.leave(note)
    }
    TapHandler {
        id: tap
        enabled: note.tappable
        gesturePolicy: TapHandler.ReleaseWithinBounds
        onTapped: note.clicked()
    }
}
