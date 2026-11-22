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
    readonly property real lineGap: 10

    spacing: buttonGap
    rightPadding: lineGap

    PlayButton {
        diameter: note.button
        playing: note.playing
        onBubble: true
        onClicked: note.toggled()
    }
    LevelBar {
        width: note.lineWidth
        height: note.button
        thick: note.lineHeight
        value: note.played
    }
}
