pragma ComponentBehavior: Bound
import QtQuick

Item {
    id: tile

    property string source
    property int turn: 0
    property string name
    property real corner: Tokens.control

    RoundedBox {
        anchors.fill: parent
        radius: tile.corner
        color: "black"
    }
    VideoFeed {
        anchors.fill: parent
        source: tile.source
        turn: tile.turn
        fill: true
        radius: tile.corner
    }
    Scrim {
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        height: Math.min(parent.height / 2, Tokens.roundControl)
        radius: tile.corner
        fromBottom: true
        visible: tile.name !== ""
    }
    StageLabel {
        anchors.left: parent.left
        anchors.bottom: parent.bottom
        anchors.margins: Tokens.controlGap
        width: parent.width - 2 * Tokens.controlGap
        role: "caption"
        text: tile.name
    }
}
