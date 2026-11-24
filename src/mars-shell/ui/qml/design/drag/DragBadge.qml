pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: badge

    property string glyph
    property string word
    property point at
    property bool shown: false
    property bool refused: false
    readonly property real offset: 14

    x: at.x + offset
    y: at.y + offset
    width: pill.width
    height: pill.height
    opacity: shown ? 1 : 0
    visible: opacity > 0
    Behavior on opacity { NumberAnimation { duration: Tokens.stateMs } }

    Rectangle {
        id: pill
        width: words.implicitWidth + 2 * Tokens.dropPillPadX
        height: words.implicitHeight + 2 * Tokens.dropPillPadY
        radius: height / 2
        color: badge.refused ? Theme.mix(Theme.bg, Theme.fg, Tokens.dropRefusedMix) : Theme.accent
        Row {
            id: words
            anchors.centerIn: parent
            spacing: Tokens.controlGap
            Glyph {
                anchors.verticalCenter: parent.verticalCenter
                font.pixelSize: Tokens.iconSize
                color: Theme.bg
                text: badge.refused ? Tokens.glyphBlock : badge.glyph
            }
            Txt {
                anchors.verticalCenter: parent.verticalCenter
                visible: !badge.refused
                role: "strong"
                color: Theme.bg
                text: badge.word
            }
        }
    }
}
