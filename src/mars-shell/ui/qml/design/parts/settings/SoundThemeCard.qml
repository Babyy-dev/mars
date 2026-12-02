pragma ComponentBehavior: Bound
import QtQuick

ChoiceCard {
    id: card

    required property string name
    property bool playable: true
    property bool previewing: false
    signal played()

    readonly property real padY: 9

    nameLine: nameText
    implicitWidth: Tokens.schemeCardWidth
    implicitHeight: Tokens.iconButton + 2 * padY

    PlayButton {
        id: play
        x: (card.height - height) / 2
        anchors.verticalCenter: parent.verticalCenter
        shown: card.playable
        busy: card.previewing
        onClicked: card.played()
    }
    Txt {
        id: nameText
        x: play.x + play.width + Tokens.markGap
        width: card.nameEnd - x
        height: parent.height
        role: "strong"
        elide: Text.ElideRight
        text: card.name
    }
}
