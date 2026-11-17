pragma ComponentBehavior: Bound
import QtQuick

Row {
    id: note

    property bool playing: false
    property real played: 0
    signal toggled()

    readonly property real button: 28
    readonly property real buttonGap: 8
    readonly property real lineWidth: 120
    readonly property real lineHeight: 3
    readonly property real trackAlpha: 0.25
    readonly property real lineGap: 10
    readonly property real glyphSize: 15

    spacing: buttonGap
    rightPadding: lineGap

    Item {
        id: play
        width: note.button
        height: note.button
        Tint {
            anchors.fill: parent
            radius: width / 2
            level: Tokens.fill + (hover.hovered ? Tokens.hover : 0)
        }
        Glyph {
            anchors.centerIn: parent
            text: note.playing ? "\u{F03E4}" : "\u{F040A}"
            color: Theme.fg
            font.pixelSize: note.glyphSize
        }
        HoverHandler {
            id: hover
            cursorShape: Qt.PointingHandCursor
            onHoveredChanged: hovered ? Tip.hover(play, note.playing ? "Pause" : "Play") : Tip.leave(play)
        }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: note.toggled()
        }
    }
    Item {
        width: note.lineWidth
        height: note.button
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            height: note.lineHeight
            radius: height / 2
            color: Theme.alpha(Theme.fg, note.trackAlpha)
        }
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            visible: note.played > 0
            width: Math.max(height, parent.width * Tokens.unit(note.played))
            height: note.lineHeight
            radius: height / 2
            color: Theme.fg
        }
    }
}
